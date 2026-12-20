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

#[test]
fn local_lyric_choice_and_offset_follow_identity_when_track_ids_shift() {
    use crate::actor::{SubtitleMessage, SubtitleSource};
    use crate::player_worker::remembered::subtitles::TrackIdentity;
    use karaoke_core::LyricOffset;
    use std::collections::BTreeMap;

    let mut scenario = Scenario::new();
    let root = tempfile::tempdir().unwrap();
    let song = SongId::new("song.mp4".into()).unwrap();
    let source = fixture_version(root.path(), "song.mp4");
    let local = fixture_version(root.path(), "song.lrc");
    let offset = LyricOffset::new(-150).unwrap();
    let mut choices = Choices::new();
    choices.save_selection(song.clone(), source, SubtitleChoice::new(2), Some(local));
    choices.save_offset(song, source, TrackIdentity::Local(local), offset);
    let (sender, updates) = watch::channel(choices.clone());
    scenario.session.subtitles.configure((choices, sender));
    scenario.session.source_tuning(scenario.token, Some(source));
    let (reply, mut response) = oneshot::channel();
    scenario.session.subtitle_message(SubtitleMessage::Source(
        scenario.token,
        SubtitleSource {
            tracks: vec![
                WireSubtitleTrack {
                    id: 2,
                    label: "Other".into(),
                },
                WireSubtitleTrack {
                    id: 3,
                    label: "Local: song.lrc".into(),
                },
            ],
            local: BTreeMap::from([(3, local)]),
            default: SubtitleChoice::new(2),
        },
        reply,
    ));
    assert_eq!(
        response.try_recv().unwrap(),
        (Some(SubtitleChoice::new(3)), offset)
    );
    scenario.session.subtitle_message(SubtitleMessage::Loaded(
        scenario.token,
        SubtitleChoice::new(3),
        SubtitleRestore::Retained,
        offset,
    ));
    scenario
        .session
        .player_observed(PlaybackObservation::Loaded(scenario.token));
    verify_track_offsets(&mut scenario);
    assert_lyric_reconnect(&mut scenario.session);
    assert_eq!(updates.borrow().timing.len(), 2);
}

fn fixture_version(root: &std::path::Path, name: &str) -> SourceVersion {
    let path = root.join(name);
    std::fs::write(&path, name).unwrap();
    SourceVersion::from(&std::fs::metadata(path).unwrap())
}

fn verify_track_offsets(scenario: &mut Scenario) {
    use karaoke_core::LyricOffset;

    let token = scenario.token;
    send(&mut scenario.session, scenario.host, 1, select(token, 2));
    let request = scenario.requests.try_recv().unwrap();
    assert_eq!(
        request.lyric_offsets,
        Some((LyricOffset::NEUTRAL, LyricOffset::new(-150).unwrap()))
    );
    scenario.session.tuning_finished(request, true);
    send(
        &mut scenario.session,
        scenario.guest,
        2,
        Intent::SetLyricOffset {
            play_token: token.get(),
            track_id: 3,
            offset_ms: 100,
        },
    );
    assert!(scenario.requests.try_recv().is_err());
    send(
        &mut scenario.session,
        scenario.guest,
        3,
        Intent::SetLyricOffset {
            play_token: token.get(),
            track_id: 2,
            offset_ms: 100,
        },
    );
    let request = scenario.requests.try_recv().unwrap();
    scenario.session.tuning_finished(request, true);
    assert!(matches!(
        scenario.session.lyric_snapshot(),
        Some(ServerMessage::LyricTiming {
            track_id: 2,
            offset_ms: 100,
            ..
        })
    ));
    send(&mut scenario.session, scenario.host, 2, select(token, 3));
    let request = scenario.requests.try_recv().unwrap();
    assert_eq!(
        request.lyric_offsets,
        Some((
            LyricOffset::new(-150).unwrap(),
            LyricOffset::new(100).unwrap()
        ))
    );
    scenario.session.tuning_finished(request, true);
}

fn assert_lyric_reconnect(session: &mut Session) {
    let (_, mut reconnect) = join(session, WireRole::Guest);
    assert!(
        std::iter::from_fn(|| reconnect.try_recv().ok()).any(|frame| matches!(
            frame,
            ServerMessage::LyricTiming {
                track_id: 3,
                offset_ms: -150,
                ..
            }
        ))
    );
}

#[test]
fn replaced_local_lyric_retires_saved_selection_and_timing_even_with_same_id() {
    use crate::actor::{SubtitleMessage, SubtitleSource};
    use crate::player_worker::remembered::subtitles::TrackIdentity;
    use karaoke_core::LyricOffset;
    use std::collections::BTreeMap;

    let mut scenario = Scenario::new();
    let root = tempfile::tempdir().unwrap();
    let song = SongId::new("song.mp4".into()).unwrap();
    let source = fixture_version(root.path(), "song.mp4");
    let before = fixture_version(root.path(), "old.lrc");
    let after = fixture_version(root.path(), "new.lrc");
    let mut choices = Choices::new();
    choices.save_selection(song.clone(), source, SubtitleChoice::new(1), Some(before));
    choices.save_offset(
        song,
        source,
        TrackIdentity::Local(before),
        LyricOffset::new(200).unwrap(),
    );
    let (sender, updates) = watch::channel(choices.clone());
    scenario.session.subtitles.configure((choices, sender));
    scenario.session.source_tuning(scenario.token, Some(source));
    let (reply, mut response) = oneshot::channel();
    scenario.session.subtitle_message(SubtitleMessage::Source(
        scenario.token,
        SubtitleSource {
            tracks: vec![WireSubtitleTrack {
                id: 1,
                label: "Local: song.lrc".into(),
            }],
            local: BTreeMap::from([(1, after)]),
            default: SubtitleChoice::new(1),
        },
        reply,
    ));
    assert_eq!(response.try_recv().unwrap(), (None, LyricOffset::NEUTRAL));
    assert!(updates.borrow().selected.is_empty());
    assert!(updates.borrow().local.is_empty());
    assert!(updates.borrow().timing.is_empty());
}
