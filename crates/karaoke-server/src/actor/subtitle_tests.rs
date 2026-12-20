use std::collections::BTreeSet;

use karaoke_core::{PlayToken, PlaybackObservation, SongId, SubtitleChoice};
use karaoke_protocol::{Intent, ServerMessage, WireRejection, WireRole, WireSubtitleTrack};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, ReceiptRequest, Session, SubtitleRestore};
use crate::player_worker::{
    TuningRequest,
    remembered::{SourceVersion, subtitles::Choices},
};

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let connection = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (connection, frames)
}

fn send(session: &mut Session, connection: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn select(token: PlayToken, track_id: u32) -> Intent {
    Intent::SelectSubtitle {
        play_token: token.get(),
        track_id,
    }
}

fn restore(
    session: &mut Session,
    token: PlayToken,
    version: SourceVersion,
) -> Option<SubtitleChoice> {
    session.source_tuning(token, Some(version));
    let (reply, mut result) = oneshot::channel();
    session.subtitle_source(
        token,
        vec![
            WireSubtitleTrack {
                id: 1,
                label: "English".into(),
            },
            WireSubtitleTrack {
                id: 2,
                label: "中文".into(),
            },
        ],
        reply,
    );
    result.try_recv().unwrap()
}

fn confirmed(session: &Session, id: u32, pending: bool) {
    assert!(
        matches!(session.subtitle_snapshot(), Some(ServerMessage::Subtitles { selected, changing, .. }) if selected == id && changing == pending)
    );
}

struct Scenario {
    session: Session,
    requests: mpsc::Receiver<TuningRequest>,
    host: ConnectionId,
    guest: ConnectionId,
    guest_frames: mpsc::Receiver<ServerMessage>,
    _host_frames: mpsc::Receiver<ServerMessage>,
    token: PlayToken,
}

impl Scenario {
    fn new() -> Self {
        let mut session = Session::new(BTreeSet::from([SongId::new("song.mp4".into()).unwrap()]));
        let (sender, requests) = mpsc::channel(1);
        session.tuning.worker = Some(sender);
        // Retain the host channel so broadcasts keep this connection alive.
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
            requests,
            host,
            guest,
            guest_frames,
            _host_frames: host_frames,
            token,
        }
    }
}

#[test]
fn shared_subtitles_confirm_and_remember_only_available_choices() {
    let mut scenario = Scenario::new();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("song.mp4");
    std::fs::write(&path, b"source").unwrap();
    let source = SourceVersion::from(&std::fs::metadata(&path).unwrap());
    let (sender, updates) = watch::channel(Choices::new());
    scenario
        .session
        .subtitles
        .configure((Choices::new(), sender));
    assert_eq!(restore(&mut scenario.session, scenario.token, source), None);
    scenario.session.subtitle_loaded(
        scenario.token,
        SubtitleChoice::new(1),
        SubtitleRestore::Retained,
    );
    scenario
        .session
        .player_observed(PlaybackObservation::Loaded(scenario.token));
    send(
        &mut scenario.session,
        scenario.guest,
        2,
        select(scenario.token, 99),
    );
    assert!(
        std::iter::from_fn(|| scenario.guest_frames.try_recv().ok()).any(|frame| matches!(
            frame,
            ServerMessage::Rejected {
                command_id: 2,
                reason: WireRejection::InvalidCommand,
                ..
            }
        ))
    );
    send(
        &mut scenario.session,
        scenario.guest,
        3,
        select(scenario.token, 2),
    );
    let request = scenario.requests.try_recv().unwrap();
    confirmed(&scenario.session, 1, true);
    send(
        &mut scenario.session,
        scenario.guest,
        3,
        select(scenario.token, 2),
    );
    assert!(scenario.requests.try_recv().is_err());
    scenario.session.tuning_finished(request, true);
    confirmed(&scenario.session, 2, false);
    assert_eq!(updates.borrow().values().next().unwrap().1.get(), 2);
    let (_, mut reconnect) = join(&mut scenario.session, WireRole::Guest);
    assert!(
        std::iter::from_fn(|| reconnect.try_recv().ok())
            .any(|frame| matches!(frame, ServerMessage::Subtitles { selected: 2, .. }))
    );
    select_off_while_paused(&mut scenario);
    assert_eq!(updates.borrow().values().next().unwrap().1.get(), 0);
}

fn select_off_while_paused(scenario: &mut Scenario) {
    send(&mut scenario.session, scenario.host, 1, Intent::Pause);
    send(
        &mut scenario.session,
        scenario.host,
        2,
        select(scenario.token, 0),
    );
    let request = scenario.requests.try_recv().unwrap();
    scenario.session.tuning_finished(request, false);
    confirmed(&scenario.session, 2, false);
    send(
        &mut scenario.session,
        scenario.host,
        3,
        select(scenario.token, 0),
    );
    let request = scenario.requests.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    confirmed(&scenario.session, 0, false);
}

#[test]
fn restored_subtitle_choices_follow_rename_and_expire_on_replacement() {
    let mut scenario = Scenario::new();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("song.mp4");
    std::fs::write(&path, b"source").unwrap();
    let source = SourceVersion::from(&std::fs::metadata(&path).unwrap());
    let song = SongId::new("song.mp4".into()).unwrap();
    let renamed = SongId::new("renamed.mp4".into()).unwrap();
    let choices = Choices::from([(song.clone(), (source, SubtitleChoice::new(0)))]);
    let (sender, updates) = watch::channel(choices.clone());
    scenario.session.subtitles.configure((choices, sender));
    assert_eq!(
        restore(&mut scenario.session, scenario.token, source),
        Some(SubtitleChoice::new(0))
    );
    scenario.session.migrate_subtitles(&song, Some(&renamed));
    assert_eq!(updates.borrow().get(&renamed).unwrap().1.get(), 0);
    scenario.session.migrate_subtitles(&renamed, Some(&song));
    std::fs::write(&path, b"replaced media").unwrap();
    let replacement = SourceVersion::from(&std::fs::metadata(&path).unwrap());
    assert_eq!(
        restore(&mut scenario.session, scenario.token, replacement),
        None
    );
    assert!(updates.borrow().is_empty());
}
