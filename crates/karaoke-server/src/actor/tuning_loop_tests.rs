use super::*;
use std::time::Duration;

use karaoke_core::PracticeLoop;

fn set_loop(scenario: &mut Scenario, connection: ConnectionId, id: u64, range: (u32, u32)) {
    send(
        &mut scenario.session,
        connection,
        id,
        Intent::SetPracticeLoop {
            play_token: scenario.token.get(),
            start_ms: range.0,
            end_ms: range.1,
        },
    );
}

fn reject(frames: &mut mpsc::Receiver<ServerMessage>, id: u64, expected: WireRejection) {
    assert!(drain(frames).iter().any(|frame| matches!(frame,
        ServerMessage::Rejected { command_id, reason, .. } if *command_id == id && *reason == expected)));
}

fn shown(scenario: &Scenario) -> Option<(u32, u32)> {
    match scenario.session.practice_loop_snapshot() {
        Some(ServerMessage::PracticeLoop { range, .. }) => {
            range.map(|range| (range.start_ms, range.end_ms))
        }
        _ => None,
    }
}

fn with_duration(scenario: &mut Scenario) -> mpsc::Receiver<crate::player_worker::SeekRequest> {
    let (sender, seeks) = mpsc::channel(1);
    scenario.session.seek.worker = Some(sender);
    scenario.loaded();
    scenario
        .session
        .seek_duration(scenario.token, Duration::from_secs(20));
    seeks
}

#[test]
fn both_roles_set_a_confirmed_loop_within_the_known_duration() {
    let mut scenario = Scenario::loading();
    let (guest, host) = (scenario.guest, scenario.host);
    set_loop(&mut scenario, guest, 2, (1_000, 5_000));
    scenario.reject_guest(2, WireRejection::InvalidPlaybackState);
    let _seeks = with_duration(&mut scenario);
    set_loop(&mut scenario, guest, 3, (15_000, 20_001));
    reject(&mut scenario.guest_frames, 3, WireRejection::InvalidCommand);
    set_loop(&mut scenario, guest, 4, (5_000, 5_500));
    reject(&mut scenario.guest_frames, 4, WireRejection::InvalidCommand);
    assert!(scenario.worker.try_recv().is_err());

    set_loop(&mut scenario, guest, 5, (2_000, 12_000));
    let request = scenario.worker.try_recv().unwrap();
    assert_eq!(
        request.change,
        PitchTempoChange::Loop(PracticeLoop::new(2_000, 12_000))
    );
    assert_eq!(request.previous, PitchTempoChange::Loop(None));
    assert_eq!(shown(&scenario), None);
    scenario.session.tuning_finished(request, true);
    assert_eq!(shown(&scenario), Some((2_000, 12_000)));
    for frames in [&mut scenario.host_frames, &mut scenario.guest_frames] {
        assert!(drain(frames).iter().any(|frame| matches!(frame,
            ServerMessage::PracticeLoop { range: Some(range), .. } if range.start_ms == 2_000 && range.end_ms == 12_000)));
    }
    let (_, mut reconnect) = join(&mut scenario.session, WireRole::Guest);
    assert!(drain(&mut reconnect).iter().any(|frame| matches!(frame,
        ServerMessage::PracticeLoop { range: Some(range), .. } if range.end_ms == 12_000)));

    send(
        &mut scenario.session,
        host,
        6,
        Intent::ClearPracticeLoop {
            play_token: scenario.token.get(),
        },
    );
    let request = scenario.worker.try_recv().unwrap();
    assert_eq!(request.change, PitchTempoChange::Loop(None));
    scenario.session.tuning_finished(request, false);
    assert_eq!(shown(&scenario), Some((2_000, 12_000)));
    assert!(
        drain(&mut scenario.host_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::PitchTempoFailed { .. }))
    );
}

#[test]
fn a_new_load_clears_the_loop_and_it_is_never_remembered() {
    let mut scenario = Scenario::loading();
    let root = tempfile::tempdir().unwrap();
    let source = version(&root.path().join("song.mp4"), b"original");
    scenario.session.source_tuning(scenario.token, Some(source));
    let _seeks = with_duration(&mut scenario);
    let guest = scenario.guest;
    set_loop(&mut scenario, guest, 2, (0, 10_000));
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    assert_eq!(shown(&scenario), Some((0, 10_000)));
    send(&mut scenario.session, scenario.host, 3, Intent::Restart);
    scenario.token = scenario.session.state.current().unwrap().play_token;
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        Settings::default()
    );
    assert_eq!(shown(&scenario), None);
}

fn seek(scenario: &mut Scenario, connection: ConnectionId, id: u64, position_ms: u64) {
    send(
        &mut scenario.session,
        connection,
        id,
        Intent::Seek {
            play_token: scenario.token.get(),
            position_ms,
        },
    );
}

#[test]
fn a_seek_outside_the_loop_ends_it_and_a_seek_inside_keeps_it() {
    let mut scenario = Scenario::loading();
    let guest = scenario.guest;
    let mut seeks = with_duration(&mut scenario);
    set_loop(&mut scenario, guest, 2, (2_000, 12_000));
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);

    seek(&mut scenario, guest, 3, 4_000);
    assert_eq!(seeks.try_recv().unwrap().position, Duration::from_secs(4));
    assert!(
        scenario.worker.try_recv().is_err(),
        "a seek inside the loop leaves it alone"
    );

    seek(&mut scenario, guest, 4, 15_000);
    assert_eq!(seeks.try_recv().unwrap().position, Duration::from_secs(15));
    let clear = scenario.worker.try_recv().unwrap();
    assert_eq!(clear.change, PitchTempoChange::Loop(None));
    scenario.session.tuning_finished(clear, true);
    assert_eq!(shown(&scenario), None, "the loop ends for everyone");

    set_loop(&mut scenario, guest, 5, (2_000, 12_000));
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    seek(&mut scenario, guest, 6, 30_000);
    reject(&mut scenario.guest_frames, 6, WireRejection::InvalidCommand);
    assert!(
        scenario.worker.try_recv().is_err(),
        "an invalid seek leaves the loop in place"
    );
    assert_eq!(shown(&scenario), Some((2_000, 12_000)));
}

#[test]
fn undoing_a_skip_reloads_the_song_and_seeks_back_to_where_it_was() {
    let mut scenario = Scenario::loading();
    let guest = scenario.guest;
    let mut seeks = with_duration(&mut scenario);
    scenario
        .session
        .player_observed(PlaybackObservation::Position {
            token: scenario.token,
            elapsed: Duration::from_secs(9),
        });
    send(&mut scenario.session, guest, 2, Intent::Skip);
    assert!(
        scenario.session.state.current().is_none(),
        "the room is quiet"
    );
    send(&mut scenario.session, guest, 3, Intent::UndoSkip);
    let current = scenario
        .session
        .state
        .current()
        .expect("the song is back")
        .play_token;
    assert_ne!(current, scenario.token);
    assert!(seeks.try_recv().is_err(), "the seek waits for the new load");
    scenario
        .session
        .player_observed(PlaybackObservation::Loaded(current));
    scenario
        .session
        .seek_duration(current, Duration::from_secs(20));
    let resume = seeks.try_recv().expect("the undone song resumes");
    assert_eq!(
        (resume.token, resume.position),
        (current, Duration::from_secs(9))
    );
    scenario
        .session
        .seek_duration(current, Duration::from_secs(21));
    assert!(seeks.try_recv().is_err(), "it resumes once");
    send(&mut scenario.session, guest, 4, Intent::UndoSkip);
    reject(
        &mut scenario.guest_frames,
        4,
        WireRejection::InvalidPlaybackState,
    );
}
