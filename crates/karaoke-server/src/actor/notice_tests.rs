use std::{collections::BTreeSet, time::Duration};

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_protocol::{Intent, ServerMessage, WireRole};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, Message, ReceiptRequest, Session, mailbox};
use crate::tv_notices::{Notice, TvMessage};

fn session() -> (Session, mpsc::Receiver<TvMessage>) {
    let mut session = Session::new(BTreeSet::from([
        SongId::new("one.mp4".into()).unwrap(),
        SongId::new("two.mp4".into()).unwrap(),
    ]));
    let (sender, notices) = mpsc::channel(32);
    session.notices.sender = Some(sender);
    (session, notices)
}

fn join(session: &mut Session) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let id = session
        .join(WireRole::Guest, None, outbound, CancellationToken::new())
        .unwrap();
    (id, frames)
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

fn add(session: &mut Session, connection: ConnectionId, command_id: u64, song: &str) {
    send(
        session,
        connection,
        command_id,
        Intent::AddToQueue {
            song_id: song.into(),
        },
    );
}

fn drain(notices: &mut mpsc::Receiver<TvMessage>) -> Vec<TvMessage> {
    std::iter::from_fn(|| notices.try_recv().ok()).collect()
}

fn shown(messages: &[TvMessage]) -> Vec<(String, String)> {
    messages
        .iter()
        .filter_map(|message| match message {
            TvMessage::Show(item) => Some(item.notice.lines()),
            TvMessage::Renamed(..) => None,
        })
        .collect()
}

#[test]
fn joins_adds_renames_and_skips_reach_the_tv() {
    let (mut session, mut notices) = session();
    let (mei, _frames) = join(&mut session);
    let joined = drain(&mut notices);
    assert!(
        matches!(joined.as_slice(), [TvMessage::Show(item)] if matches!(item.notice, Notice::Joined { .. })),
        "a new participant is welcomed: {joined:?}"
    );
    send(
        &mut session,
        mei,
        1,
        Intent::RenameSelf { name: "Mei".into() },
    );
    assert!(
        drain(&mut notices)
            .iter()
            .any(|message| matches!(message, TvMessage::Renamed(_, name) if name == "Mei")),
        "renames reach the board"
    );
    add(&mut session, mei, 2, "one.mp4");
    let play = session.state.current().unwrap().play_token;
    session.player_observed(PlaybackObservation::Loaded(play));
    add(&mut session, mei, 3, "two.mp4");
    assert_eq!(
        shown(&drain(&mut notices)),
        [
            (
                "Mei added a song".to_owned(),
                "one.mp4 · starting now".to_owned()
            ),
            (
                "Mei added a song".to_owned(),
                "two.mp4 · 1st in line".to_owned()
            ),
        ],
        "each accepted add is announced"
    );
    send(&mut session, mei, 4, Intent::Skip);
    let next = session.state.current().unwrap().play_token;
    let skipped = drain(&mut notices);
    assert!(
        matches!(skipped.as_slice(), [TvMessage::Show(item)] if item.token == Some(next) && matches!(item.notice, Notice::Skipped { .. })),
        "the skip notice belongs to the next song: {skipped:?}"
    );
    send(&mut session, mei, 5, Intent::UndoSkip);
    assert!(
        shown(&drain(&mut notices)).is_empty(),
        "undoing a skip is quiet"
    );
}

#[test]
fn the_next_singer_is_called_from_the_reported_length() {
    let (mut session, mut notices) = session();
    let (mei, _frames) = join(&mut session);
    add(&mut session, mei, 1, "one.mp4");
    let play = session.state.current().unwrap().play_token;
    session.player_observed(PlaybackObservation::Loaded(play));
    add(&mut session, mei, 2, "two.mp4");
    drain(&mut notices);
    mailbox::dispatch(
        &mut session,
        Message::SeekDuration(play, Duration::from_secs(180)),
    );
    session.player_observed(PlaybackObservation::Position {
        token: play,
        elapsed: Duration::from_secs(100),
    });
    assert!(drain(&mut notices).is_empty(), "not yet");
    session.player_observed(PlaybackObservation::Position {
        token: play,
        elapsed: Duration::from_secs(151),
    });
    let called = shown(&drain(&mut notices));
    assert_eq!(called.len(), 1, "called once: {called:?}");
    assert!(called[0].0.starts_with("Up next: "), "{called:?}");
}

#[test]
fn without_a_tv_board_nothing_is_queued() {
    let mut session = Session::new(BTreeSet::from([SongId::new("one.mp4".into()).unwrap()]));
    let (mei, _frames) = join(&mut session);
    add(&mut session, mei, 1, "one.mp4");
    assert!(
        session.notices.sender.is_none(),
        "the notice board is optional"
    );
}
