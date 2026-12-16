use std::{path::Path, time::Duration};

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_player::{Player, PlayerEvent};
use karaoke_protocol::{Intent, ServerMessage, SessionToken, WireInstrumentalStatus, WireRole};
use karaoke_testkit::FakePlayer;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, OUTBOUND_CAPACITY, ReceiptRequest, Session};
use crate::{player_worker::Desired, separator_worker::Preparation};

fn connect(
    session: &mut Session,
    role: WireRole,
    token: Option<SessionToken>,
) -> (
    ConnectionId,
    Option<SessionToken>,
    mpsc::Receiver<ServerMessage>,
) {
    let (sender, mut receiver) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, token, sender, CancellationToken::new())
        .expect("connect");
    let ServerMessage::Welcome { token, .. } = receiver.try_recv().expect("welcome") else {
        panic!("expected welcome");
    };
    assert!(matches!(
        receiver.try_recv(),
        Ok(ServerMessage::Snapshot { .. })
    ));
    (id, token, receiver)
}

fn send(session: &mut Session, client: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        client,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn add(session: &mut Session, guest: ConnectionId, id: u64, song: &str) {
    send(
        session,
        guest,
        id,
        Intent::AddToQueue {
            song_id: song.to_owned(),
        },
    );
}

// The fake separator holds the claimed job until the test supplies its outcome.
struct FakeSeparator(mpsc::Receiver<SongId>);

impl FakeSeparator {
    fn take(&mut self, expected: &str) -> SongId {
        let song = self.0.try_recv().expect("separator received a job");
        assert_eq!(song.as_str(), expected);
        self.assert_idle();
        song
    }

    fn assert_idle(&mut self) {
        assert!(self.0.try_recv().is_err(), "only one job can be claimed");
    }
}

#[test]
fn guest_requests_prioritize_current_then_latest_pending_order_and_reconnect_with_shared_status() {
    use WireInstrumentalStatus::{Failed, Preparing, Ready};
    let names = ["A.mp4", "B.mp4", "C.mp4", "D.mp4", "Unused.mp4"];
    let mut session = Session::new(
        names
            .into_iter()
            .map(|name| SongId::new(name.to_owned()).expect("fixture"))
            .collect(),
    );
    let (work, receiver) = mpsc::channel(1);
    let mut fake = FakeSeparator(receiver);
    session.configure_separator(work);
    let (desired, mut player) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (guest, token, mut live) = connect(&mut session, WireRole::Guest, None);
    let (host, host_token, _host_frames) = connect(&mut session, WireRole::Host, None);
    fake.assert_idle();

    add(&mut session, guest, 1, "A.mp4");
    let a = fake.take("A.mp4");
    queue_requests_and_pause(&mut session, guest, host);
    fake.assert_idle();

    let playback = session.state.clone();
    player.borrow_and_update();
    session.instrumental_finished(a, Preparation::Failed);
    assert_eq!(
        session.state, playback,
        "separator failure cannot modify playback or the queue"
    );
    assert!(
        !player.has_changed().expect("player still connected"),
        "no new player instruction"
    );
    let b = fake.take("B.mp4");
    assert_update(&mut live, "A.mp4", Failed);
    session.disconnect(guest);
    session.disconnect(host);

    session.instrumental_finished(b, Preparation::Ready);
    let d = fake.take("D.mp4");
    session.instrumental_finished(d, Preparation::Failed);
    let c = fake.take("C.mp4");
    let expected = [
        ("A.mp4", Failed),
        ("B.mp4", Ready),
        ("C.mp4", Preparing),
        ("D.mp4", Failed),
    ];
    for (role, connection_token) in [(WireRole::Guest, token), (WireRole::Host, host_token)] {
        assert_reconnect(&mut session, role, connection_token, expected);
    }
    session.instrumental_finished(c, Preparation::Ready);
    fake.assert_idle();
    assert_eq!(session.state, playback);
}

fn queue_requests_and_pause(session: &mut Session, guest: ConnectionId, host: ConnectionId) {
    for (id, song) in [
        (2, "B.mp4"),
        (3, "C.mp4"),
        (4, "D.mp4"),
        (5, "B.mp4"),
        (6, "C.mp4"),
    ] {
        add(session, guest, id, song);
    }
    send(session, guest, 7, Intent::Skip);
    let current = session.state.current().expect("B loads");
    assert_eq!(current.entry.song.as_str(), "B.mp4");
    let mut player = FakePlayer::default();
    let source = Path::new(current.entry.song.as_str());
    player.set_duration(source.to_path_buf(), Duration::from_secs(30));
    player
        .load(source, current.play_token)
        .expect("fake playback load");
    let Some(PlayerEvent::Loaded(token)) = player.next_event() else {
        panic!("fake playback ready");
    };
    session.player_observed(PlaybackObservation::Loaded(token));
    send(session, guest, 8, Intent::Pause);
    send(
        session,
        host,
        1,
        Intent::Reorder {
            entry: 4,
            after: None,
        },
    );
}

fn assert_update(
    frames: &mut mpsc::Receiver<ServerMessage>,
    id: &str,
    expected: WireInstrumentalStatus,
) {
    assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(
        frame, ServerMessage::InstrumentalChanged { song_id, status, .. } if song_id == id && status == expected
    )));
}

fn assert_reconnect(
    session: &mut Session,
    role: WireRole,
    token: Option<SessionToken>,
    expected: [(&str, WireInstrumentalStatus); 4],
) {
    let (_, _, mut frames) = connect(session, role, token);
    let ServerMessage::Instrumentals { songs, .. } = frames.try_recv().expect("shared status")
    else {
        panic!("expected instrumental snapshot");
    };
    assert_eq!(
        songs,
        expected
            .into_iter()
            .map(|(id, status)| (id.to_owned(), status))
            .collect()
    );
}
