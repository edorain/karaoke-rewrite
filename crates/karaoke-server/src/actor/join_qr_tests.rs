use std::collections::BTreeSet;

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_protocol::{Intent, ServerMessage, WireEvent, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, ReceiptRequest, Session};

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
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

#[test]
fn qr_visibility_is_shared_reconnectable_and_resets_after_playback() {
    let mut session = Session::new(BTreeSet::from([SongId::new("song.mp4".into()).unwrap()]));
    let (sender, desired) = watch::channel(false);
    session.join_qr = Some(sender);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    let ServerMessage::Welcome { token, .. } = guest_frames.try_recv().unwrap() else {
        panic!("welcome")
    };
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        guest,
        1,
        Intent::AddToQueue {
            song_id: "song.mp4".into(),
        },
    );
    let play = session.state.current().unwrap().play_token;
    session.player_observed(PlaybackObservation::Loaded(play));
    send(&mut session, guest, 2, Intent::SetJoinQr { visible: true });
    assert!(*desired.borrow());
    assert!(std::iter::from_fn(|| host_frames.try_recv().ok()).any(|frame| matches!(frame, ServerMessage::Event { events, .. } if events.contains(&WireEvent::JoinQrChanged { visible: true }))));
    let revision = session.state.revision();
    send(&mut session, guest, 2, Intent::SetJoinQr { visible: true });
    assert_eq!(revision, session.state.revision());
    session.disconnect(guest);
    let (outbound, mut restored) = mpsc::channel(64);
    session
        .join(WireRole::Guest, token, outbound, CancellationToken::new())
        .unwrap();
    assert!(
        std::iter::from_fn(|| restored.try_recv().ok())
            .any(|frame| matches!(frame, ServerMessage::JoinQr { visible: true, .. }))
    );
    send(&mut session, host, 3, Intent::SetJoinQr { visible: false });
    assert!(!*desired.borrow());
    send(&mut session, host, 4, Intent::SetJoinQr { visible: true });
    session.player_observed(PlaybackObservation::Ended(play));
    assert!(!*desired.borrow());
}
