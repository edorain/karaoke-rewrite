use super::*;
use karaoke_core::VideoOffset;

fn offset(scenario: &mut Scenario, connection: ConnectionId, id: u64, offset_ms: i16) {
    send(
        &mut scenario.session,
        connection,
        id,
        Intent::SetVideoOffset {
            play_token: scenario.token.get(),
            offset_ms,
        },
    );
}

fn confirmed(scenario: &Scenario, value: i16, changing: bool) {
    assert!(
        matches!(scenario.session.tuning_snapshot(), Some(ServerMessage::PitchTempo {
        video_offset_ms, changing: pending, ..
    }) if video_offset_ms == value && pending == changing)
    );
}

#[test]
fn both_roles_adjust_confirmed_video_timing_and_restart_restores_it() {
    let mut scenario = Scenario::loading();
    let guest = scenario.guest;
    let host = scenario.host;
    let root = tempfile::tempdir().unwrap();
    let source = version(&root.path().join("song.mp4"), b"original");
    scenario.session.source_tuning(scenario.token, Some(source));
    offset(&mut scenario, guest, 2, -50);
    scenario.reject_guest(2, WireRejection::InvalidPlaybackState);
    scenario.loaded();
    offset(&mut scenario, guest, 3, -50);
    let request = scenario.worker.try_recv().unwrap();
    assert_eq!(
        request.change,
        PitchTempoChange::VideoOffset(VideoOffset::new(-50).unwrap())
    );
    confirmed(&scenario, 0, true);
    offset(&mut scenario, guest, 3, -50);
    assert!(scenario.worker.try_recv().is_err());
    scenario.session.tuning_finished(request, true);
    confirmed(&scenario, -50, false);
    scenario.assert_tuning(0, 100, false);
    let (_, mut reconnect) = join(&mut scenario.session, WireRole::Guest);
    assert!(drain(&mut reconnect).iter().any(|frame| matches!(
        frame,
        ServerMessage::PitchTempo {
            video_offset_ms: -50,
            ..
        }
    )));
    send(&mut scenario.session, host, 1, Intent::Pause);
    offset(&mut scenario, host, 2, 100);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, false);
    confirmed(&scenario, -50, false);
    offset(&mut scenario, host, 3, 100);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    send(&mut scenario.session, host, 4, Intent::Restart);
    scenario.token = scenario.session.state.current().unwrap().play_token;
    let settings = scenario.session.source_tuning(scenario.token, Some(source));
    assert_eq!(settings.video_offset.get(), 100);
    scenario.session.started_tuning(scenario.token, settings);
    confirmed(&scenario, 100, false);
    scenario.loaded();
    offset(&mut scenario, guest, 4, 0);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    confirmed(&scenario, 0, false);
}

#[test]
fn restored_offset_follows_rename_and_replacement_retires_it() {
    use crate::player_worker::remembered::persistence::Offsets;
    let root = tempfile::tempdir().unwrap();
    let source = version(&root.path().join("song.mp4"), b"original");
    let song = SongId::new("song.mp4".into()).unwrap();
    let renamed = SongId::new("renamed.mp4".into()).unwrap();
    let saved = Offsets::from([(song.clone(), (source, VideoOffset::new(150).unwrap()))]);
    let (sender, updates) = tokio::sync::watch::channel(saved.clone());
    let mut scenario = Scenario::loading();
    scenario
        .session
        .tuning
        .configure_persistence((saved, sender));
    let restored = scenario.session.source_tuning(scenario.token, Some(source));
    assert_eq!(restored.video_offset.get(), 150);
    assert_eq!(restored.pitch, Semitones::NEUTRAL);
    assert_eq!(restored.tempo, Tempo::NORMAL);
    scenario.session.migrate_tuning(&song, Some(&renamed));
    assert_eq!(updates.borrow().get(&renamed).unwrap().1.get(), 150);
    assert!(!updates.borrow().contains_key(&song));
    scenario.session.migrate_tuning(&renamed, Some(&song));
    let replacement = version(&root.path().join("song.mp4"), b"different media");
    assert_eq!(
        scenario
            .session
            .source_tuning(scenario.token, Some(replacement)),
        Settings::default()
    );
    assert!(updates.borrow().is_empty());
}
