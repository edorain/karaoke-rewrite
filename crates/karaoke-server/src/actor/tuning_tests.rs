use std::collections::BTreeSet;

use karaoke_core::{PitchTempoChange, PlayToken, PlaybackObservation, Semitones, SongId, Tempo};
use karaoke_protocol::{Intent, ServerMessage, WireRejection, WireRole};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, ReceiptRequest, Session};
use crate::player_worker::{
    TuningRequest,
    remembered::{Settings, SourceVersion},
};
use karaoke_library::Song;

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let connection = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (connection, frames)
}

fn send(session: &mut Session, connection: ConnectionId, id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id: id,
            expected_revision: None,
            command,
        },
    );
}

fn drain(frames: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
    std::iter::from_fn(|| frames.try_recv().ok()).collect()
}

struct Scenario {
    session: Session,
    worker: mpsc::Receiver<TuningRequest>,
    host: ConnectionId,
    guest: ConnectionId,
    host_frames: mpsc::Receiver<ServerMessage>,
    guest_frames: mpsc::Receiver<ServerMessage>,
    token: PlayToken,
}

impl Scenario {
    fn loading() -> Self {
        let song = SongId::new("song.mp4".into()).unwrap();
        let mut session = Session::new(BTreeSet::from([song]));
        let (sender, worker) = mpsc::channel(1);
        session.tuning.worker = Some(sender);
        let (host, host_frames) = join(&mut session, WireRole::Host);
        let (guest, guest_frames) = join(&mut session, WireRole::Guest);
        send(
            &mut session,
            guest,
            1,
            Intent::AddToQueue {
                song_id: "song.mp4".into(),
            },
        );
        let token = session.state.current().unwrap().play_token;
        Self {
            session,
            worker,
            host,
            guest,
            host_frames,
            guest_frames,
            token,
        }
    }

    fn loaded(&mut self) {
        self.session
            .player_observed(PlaybackObservation::Loaded(self.token));
    }

    fn pitch(&mut self, id: u64, semitones: i8) {
        send(
            &mut self.session,
            self.guest,
            id,
            Intent::SetPitch {
                play_token: self.token.get(),
                semitones,
            },
        );
    }

    fn tempo(&mut self, id: u64, percent: u8) {
        send(
            &mut self.session,
            self.host,
            id,
            Intent::SetTempo {
                play_token: self.token.get(),
                percent,
            },
        );
    }

    fn assert_tuning(&self, pitch: i8, tempo: u8, pending: bool) {
        assert!(matches!(self.session.tuning_snapshot(),
            Some(ServerMessage::PitchTempo { semitones, tempo_percent, changing, .. })
            if semitones == pitch && tempo_percent == tempo && changing == pending));
    }

    fn reject_guest(&mut self, id: u64, expected: WireRejection) {
        assert!(drain(&mut self.guest_frames).iter().any(|frame| matches!(frame,
            ServerMessage::Rejected { command_id, reason, .. } if *command_id == id && *reason == expected)));
    }
}

#[test]
fn shared_pitch_and_tempo_are_confirmed_independently() {
    let mut scenario = Scenario::loading();
    scenario.pitch(2, 3);
    assert!(
        scenario.worker.try_recv().is_err(),
        "loading cannot be tuned"
    );
    scenario.reject_guest(2, WireRejection::InvalidPlaybackState);
    scenario.loaded();
    scenario.pitch(3, 3);
    let request = scenario.worker.try_recv().unwrap();
    assert_eq!(
        request.change,
        PitchTempoChange::Pitch(Semitones::new(3).unwrap())
    );
    scenario.pitch(3, 3);
    assert!(
        scenario.worker.try_recv().is_err(),
        "replay cannot tune twice"
    );
    scenario.assert_tuning(0, 100, true);
    scenario.session.tuning_finished(request, true);
    assert!(
        drain(&mut scenario.host_frames)
            .iter()
            .any(|frame| matches!(
                frame,
                ServerMessage::PitchTempo {
                    semitones: 3,
                    tempo_percent: 100,
                    changing: false,
                    ..
                }
            ))
    );
    send(&mut scenario.session, scenario.host, 1, Intent::Pause);
    scenario.tempo(2, 75);
    let request = scenario.worker.try_recv().unwrap();
    assert_eq!(
        request.change,
        PitchTempoChange::Tempo(Tempo::new(75).unwrap())
    );
    scenario.session.tuning_finished(request, true);
    scenario.assert_tuning(3, 75, false);
    let (_, mut reconnect) = join(&mut scenario.session, WireRole::Guest);
    assert!(drain(&mut reconnect).iter().any(|frame| matches!(
        frame,
        ServerMessage::PitchTempo {
            semitones: 3,
            tempo_percent: 75,
            changing: false,
            ..
        }
    )));
}

#[test]
fn tuning_rejects_invalid_or_stale_requests_and_discards_old_results() {
    let mut scenario = Scenario::loading();
    scenario.loaded();
    scenario.pitch(2, 7);
    scenario.reject_guest(2, WireRejection::InvalidCommand);
    scenario.pitch(3, -6);
    let request = scenario.worker.try_recv().unwrap();
    scenario.pitch(4, 3);
    scenario.reject_guest(4, WireRejection::Busy);
    scenario.session.tuning_finished(request, false);
    scenario.assert_tuning(0, 100, false);
    assert!(
        drain(&mut scenario.guest_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::PitchTempoFailed { .. }))
    );
    assert!(
        !drain(&mut scenario.host_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::PitchTempoFailed { .. }))
    );
    scenario.pitch(5, 6);
    let request = scenario.worker.try_recv().unwrap();
    send(&mut scenario.session, scenario.host, 1, Intent::Restart);
    scenario.session.tuning_finished(request, true);
    scenario.assert_tuning(0, 100, false);
    scenario.pitch(6, 0);
    assert!(scenario.worker.try_recv().is_err());
    scenario.reject_guest(6, WireRejection::Stale);
}

fn tune_song(source: SourceVersion) -> (Scenario, Settings) {
    let mut scenario = Scenario::loading();
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        Settings::default()
    );
    scenario.loaded();
    scenario.pitch(2, 3);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    scenario.tempo(1, 75);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    (
        scenario,
        Settings {
            pitch: Semitones::new(3).unwrap(),
            tempo: Tempo::new(75).unwrap(),
            video_offset: karaoke_core::VideoOffset::NEUTRAL,
        },
    )
}

fn version(path: &std::path::Path, bytes: &[u8]) -> SourceVersion {
    std::fs::write(path, bytes).unwrap();
    SourceVersion::from(&std::fs::metadata(path).unwrap())
}

fn queue_song(scenario: &mut Scenario, command: u64, song: &SongId) {
    send(
        &mut scenario.session,
        scenario.guest,
        command,
        Intent::AddToQueue {
            song_id: song.as_str().into(),
        },
    );
    scenario.token = scenario.session.state.current().unwrap().play_token;
}

#[test]
fn remembered_tuning_survives_restart_and_follows_rename() {
    let root = tempfile::tempdir().unwrap();
    let source = version(&root.path().join("song.mp4"), b"original");
    let (mut scenario, expected) = tune_song(source);
    scenario.pitch(3, -4);
    let failed = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(failed, false);
    scenario.pitch(4, 6);
    let stale = scenario.worker.try_recv().unwrap();
    send(&mut scenario.session, scenario.host, 2, Intent::Restart);
    scenario.session.tuning_finished(stale, true);
    scenario.token = scenario.session.state.current().unwrap().play_token;
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        expected
    );
    scenario.session.started_tuning(scenario.token, expected);
    scenario.assert_tuning(3, 75, false);
    send(&mut scenario.session, scenario.host, 3, Intent::Skip);
    let old = SongId::new("song.mp4".into()).unwrap();
    let new = SongId::new("renamed.mp4".into()).unwrap();
    assert!(scenario.session.publish_library_change(
        Some(&old),
        Some(Song {
            id: new.clone(),
            title: "renamed".into()
        })
    ));
    std::fs::rename(
        root.path().join("song.mp4"),
        root.path().join("renamed.mp4"),
    )
    .unwrap();
    let renamed = SourceVersion::from(&std::fs::metadata(root.path().join("renamed.mp4")).unwrap());
    assert_eq!(source, renamed);
    queue_song(&mut scenario, 5, &new);
    assert_eq!(
        scenario
            .session
            .source_tuning(scenario.token, Some(renamed)),
        expected
    );
}

#[test]
fn remembered_tuning_expires_on_replacement_or_deletion() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("song.mp4");
    let source = version(&path, b"original");
    let (mut scenario, _) = tune_song(source);
    let replacement = version(&path, b"replacement media");
    let song = SongId::new("song.mp4".into()).unwrap();
    send(&mut scenario.session, scenario.host, 2, Intent::Skip);
    queue_song(&mut scenario, 3, &song);
    assert_eq!(
        scenario
            .session
            .source_tuning(scenario.token, Some(replacement)),
        Settings::default()
    );
    scenario.loaded();
    scenario.pitch(4, 2);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    send(&mut scenario.session, scenario.host, 3, Intent::Skip);
    assert!(scenario.session.publish_library_change(Some(&song), None));
    assert!(scenario.session.publish_library_change(
        None,
        Some(Song {
            id: song.clone(),
            title: "song".into()
        })
    ));
    queue_song(&mut scenario, 5, &song);
    assert_eq!(
        scenario
            .session
            .source_tuning(scenario.token, Some(replacement)),
        Settings::default()
    );
}

#[test]
fn remembered_tuning_is_per_song_and_neutral_reset_is_remembered() {
    let root = tempfile::tempdir().unwrap();
    let source = version(&root.path().join("song.mp4"), b"original");
    let (mut scenario, expected) = tune_song(source);
    let other = SongId::new("other.mp4".into()).unwrap();
    let original = SongId::new("song.mp4".into()).unwrap();
    let original_song = Song {
        id: original.clone(),
        title: "song".into(),
    };
    assert!(
        scenario
            .session
            .publish_library_change(None, Some(original_song))
    );
    assert!(scenario.session.publish_library_change(
        None,
        Some(Song {
            id: other.clone(),
            title: "other".into()
        })
    ));
    send(&mut scenario.session, scenario.host, 2, Intent::Skip);
    queue_song(&mut scenario, 3, &other);
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        Settings::default()
    );
    send(&mut scenario.session, scenario.host, 3, Intent::Skip);
    queue_song(&mut scenario, 4, &original);
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        expected
    );
    scenario.session.started_tuning(scenario.token, expected);
    scenario.loaded();
    scenario.pitch(5, 0);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    scenario.tempo(4, 100);
    let request = scenario.worker.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    send(&mut scenario.session, scenario.host, 5, Intent::Restart);
    scenario.token = scenario.session.state.current().unwrap().play_token;
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        Settings::default()
    );
}

#[test]
fn remembered_tuning_falls_back_to_confirmed_neutral_settings() {
    let root = tempfile::tempdir().unwrap();
    let source = version(&root.path().join("song.mp4"), b"original");
    let (mut scenario, expected) = tune_song(source);
    send(&mut scenario.session, scenario.host, 2, Intent::Restart);
    scenario.token = scenario.session.state.current().unwrap().play_token;
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        expected
    );
    scenario
        .session
        .started_tuning(scenario.token, Settings::default());
    scenario.assert_tuning(0, 100, false);
    send(&mut scenario.session, scenario.host, 3, Intent::Restart);
    scenario.token = scenario.session.state.current().unwrap().play_token;
    assert_eq!(
        scenario.session.source_tuning(scenario.token, Some(source)),
        Settings::default()
    );
}

#[path = "tuning_video_tests.rs"]
mod video;

#[path = "tuning_loop_tests.rs"]
mod practice_loop;
