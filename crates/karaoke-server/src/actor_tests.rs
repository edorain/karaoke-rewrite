use std::collections::BTreeSet;

use karaoke_core::SongId;
use karaoke_protocol::{
    ErrorCode, Intent, PublicState, ServerMessage, SessionToken, WireRejection, WireRole,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::actor::{ConnectionId, ReceiptRequest, Session};

fn song() -> SongId {
    SongId::new("song.mp4".to_owned()).expect("fixture path")
}

fn session() -> Session {
    Session::with_join_randomness(BTreeSet::from([song()]), |id| {
        let name_seed = u8::from(id >= 3);
        Ok((SessionToken::new(u128::from(id).to_be_bytes()), name_seed))
    })
}

struct Client {
    id: ConnectionId,
    rx: mpsc::Receiver<ServerMessage>,
    cancelled: CancellationToken,
    token: Option<SessionToken>,
    singer: u64,
    revision: u64,
    snapshot: PublicState,
}

fn join(
    session: &mut Session,
    role: WireRole,
    token: Option<SessionToken>,
    capacity: usize,
) -> Client {
    let (tx, mut rx) = mpsc::channel(capacity);
    let cancelled = CancellationToken::new();
    let id = session
        .join(role, token, tx, cancelled.clone())
        .expect("client joins");
    let ServerMessage::Welcome {
        token,
        client_id,
        role: granted,
        ..
    } = rx.try_recv().expect("welcome is first")
    else {
        panic!("expected welcome");
    };
    assert_eq!(
        granted, role,
        "authority comes from the listener on every join"
    );
    let ServerMessage::Snapshot {
        revision, state, ..
    } = rx.try_recv().expect("snapshot is next")
    else {
        panic!("expected snapshot");
    };
    Client {
        id,
        rx,
        cancelled,
        token,
        singer: client_id,
        revision,
        snapshot: state,
    }
}

fn request(command_id: u64, expected_revision: Option<u64>, command: Intent) -> ReceiptRequest {
    ReceiptRequest {
        command_id,
        expected_revision,
        command,
    }
}

fn added_song(command_id: u64) -> ReceiptRequest {
    request(
        command_id,
        None,
        Intent::AddToQueue {
            song_id: song().as_str().to_owned(),
        },
    )
}

fn expect_event(rx: &mut mpsc::Receiver<ServerMessage>) -> u64 {
    let ServerMessage::Event { revision, .. } = rx.try_recv().expect("event is present") else {
        panic!("expected event");
    };
    revision
}

fn snapshot_name(client: &Client) -> &str {
    &client
        .snapshot
        .singers
        .iter()
        .find(|singer| singer.client_id == client.singer)
        .expect("snapshot contains the singer")
        .name
}

#[test]
fn generated_guest_name_survives_reconnect_and_can_be_edited() {
    let mut session = session();
    let first = join(&mut session, WireRole::Guest, None, 64);
    assert_eq!(snapshot_name(&first), "Otter", "guest gets a curated name");

    session.disconnect(first.id);
    let mut resumed = join(&mut session, WireRole::Guest, first.token, 64);
    assert_eq!(resumed.singer, first.singer, "the token restores identity");
    assert_eq!(
        snapshot_name(&resumed),
        snapshot_name(&first),
        "reconnecting preserves the generated name"
    );
    session.command(
        resumed.id,
        request(
            1,
            None,
            Intent::RenameSelf {
                name: "Mélanie".to_owned(),
            },
        ),
    );
    let revision = expect_event(&mut resumed.rx);
    assert!(
        matches!(
            resumed.rx.try_recv().expect("rename receipt"),
            ServerMessage::Accepted { command_id: 1, .. }
        ),
        "the guest can replace the generated name"
    );

    let other_tab = join(&mut session, WireRole::Guest, first.token, 64);
    assert_eq!(
        other_tab.revision, revision,
        "reusing a token changes nothing"
    );
    assert_eq!(snapshot_name(&other_tab), "Mélanie", "tabs share edits");
    session.disconnect(resumed.id);
    session.disconnect(other_tab.id);
    let reconnected = join(&mut session, WireRole::Guest, first.token, 64);
    assert_eq!(
        snapshot_name(&reconnected),
        "Mélanie",
        "reconnect keeps edits"
    );
}

#[test]
fn generated_names_can_coincide_without_sharing_guest_identity() {
    let mut session = session();
    let first = join(&mut session, WireRole::Guest, None, 64);
    let second = join(&mut session, WireRole::Guest, None, 64);
    assert_eq!(snapshot_name(&first), "Otter", "first guest gets an animal");
    assert_eq!(snapshot_name(&second), "Otter", "names may coincide");
    assert_ne!(first.singer, second.singer, "identity remains distinct");
    assert_ne!(first.token, second.token, "tokens remain distinct");

    let host = join(&mut session, WireRole::Host, None, 64);
    assert_eq!(snapshot_name(&host), "Singer 3", "host keeps its default");
    let third = join(&mut session, WireRole::Guest, None, 64);
    assert_eq!(
        snapshot_name(&third),
        "Panda",
        "the random draw selects the name"
    );
}

#[test]
fn reconnect_always_snapshots_and_same_token_tabs_receive_one_event_each() {
    let mut session = session();
    let mut first = join(&mut session, WireRole::Guest, None, 64);
    let mut second = join(&mut session, WireRole::Guest, first.token, 64);
    assert_eq!(second.singer, first.singer, "tabs share a singer identity");
    assert_eq!(
        second.revision, first.revision,
        "reconnecting does not advance the session"
    );
    assert!(second.token.is_none(), "the token is only issued once");
    assert_ne!(first.id, second.id, "connections have separate identities");

    session.command(first.id, added_song(7));
    let revision = expect_event(&mut first.rx);
    assert_eq!(
        expect_event(&mut second.rx),
        revision,
        "same-token tabs see the same revision"
    );
    assert!(
        matches!(first.rx.try_recv().expect("receipt"), ServerMessage::Accepted { command_id: 7, revision: value, .. } if value == revision),
        "receipt follows the event"
    );
    assert!(
        second.rx.try_recv().is_err(),
        "the other tab does not receive the receipt"
    );

    session.disconnect(first.id);
    session.command(second.id, added_song(8));
    let revision = expect_event(&mut second.rx);
    let reconnected = join(&mut session, WireRole::Guest, first.token, 64);
    assert_eq!(
        reconnected.revision, revision,
        "the snapshot includes the latest committed change"
    );
    assert_eq!(
        reconnected.snapshot,
        session.diagnostics().state,
        "the reconnect snapshot matches the authoritative state"
    );
}

#[test]
fn two_distinct_guests_see_the_same_order_and_own_different_requests() {
    let mut session = session();
    let mut first = join(&mut session, WireRole::Guest, None, 64);
    let mut second = join(&mut session, WireRole::Guest, None, 64);
    assert_ne!(
        first.token, second.token,
        "separate joins get separate tokens"
    );
    assert_ne!(
        first.singer, second.singer,
        "separate joins get separate singers"
    );
    assert_eq!(
        expect_event(&mut first.rx),
        second.revision,
        "the first guest sees the second join"
    );

    for first_sends in [true, false] {
        let (sender, receiver) = if first_sends {
            (&mut first, &mut second)
        } else {
            (&mut second, &mut first)
        };
        session.command(sender.id, added_song(1));
        let revision = expect_event(&mut sender.rx);
        assert_eq!(
            expect_event(&mut receiver.rx),
            revision,
            "both guests see the same revision"
        );
        assert!(
            matches!(
                sender.rx.try_recv().expect("private receipt"),
                ServerMessage::Accepted { command_id: 1, .. }
            ),
            "different singers may use the same command ID"
        );
    }
    let view = session.diagnostics().state;
    let karaoke_protocol::PlaybackView::Loading { entry } = view.playback else {
        panic!("the first request should be loading");
    };
    assert_eq!(
        entry.singer_id, first.singer,
        "the first request belongs to the first guest"
    );
    assert_eq!(
        view.pending.first().map(|entry| entry.singer_id),
        Some(second.singer),
        "the next request belongs to the second guest"
    );
}

#[test]
fn dedupe_precedes_staleness_and_never_leaks_a_host_receipt_to_lan() {
    let mut session = session();
    let mut host = join(&mut session, WireRole::Host, None, 64);
    session.command(host.id, added_song(1));
    expect_event(&mut host.rx);
    let accepted = host.rx.try_recv().expect("initial receipt");
    session.command(host.id, added_song(1));
    assert_eq!(
        host.rx.try_recv().expect("retry receipt"),
        accepted,
        "an identical retry does not mutate state"
    );
    session.command(host.id, request(1, None, Intent::Skip));
    assert!(
        matches!(
            host.rx.try_recv().expect("conflict"),
            ServerMessage::Rejected {
                reason: WireRejection::Conflict,
                ..
            }
        ),
        "reusing an ID for different content conflicts"
    );
    session.command(host.id, request(2, Some(host.revision), Intent::Skip));
    assert!(
        matches!(
            host.rx.try_recv().expect("stale receipt"),
            ServerMessage::Rejected {
                reason: WireRejection::Stale,
                ..
            }
        ),
        "new IDs check the expected revision"
    );

    let rescan = request(3, None, Intent::RescanLibrary);
    session.command(host.id, rescan.clone());
    assert!(
        matches!(
            host.rx.try_recv().expect("host receipt"),
            ServerMessage::Rejected {
                command_id: 3,
                reason: WireRejection::LibraryUnavailable,
                ..
            }
        ),
        "the host passes the host-only check and gets a remembered receipt"
    );
    let mut lan = join(&mut session, WireRole::Guest, host.token, 64);
    session.command(lan.id, rescan);
    assert!(
        matches!(
            lan.rx.try_recv().expect("guest receipt"),
            ServerMessage::Rejected {
                reason: WireRejection::Forbidden,
                ..
            }
        ),
        "LAN cannot reuse a successful host receipt"
    );
}

#[test]
fn slow_clients_are_dropped_and_unknown_tokens_do_not_create_sessions() {
    let mut session = session();
    let mut active = join(&mut session, WireRole::Guest, None, 64);
    let slow = join(&mut session, WireRole::Guest, active.token, 2);
    for id in 1..=3 {
        session.command(active.id, added_song(id));
        expect_event(&mut active.rx);
        assert!(
            matches!(
                active.rx.try_recv().expect("receipt"),
                ServerMessage::Accepted { .. }
            ),
            "active client keeps receiving receipts"
        );
    }
    assert!(
        slow.cancelled.is_cancelled(),
        "a saturated client is disconnected"
    );
    let resumed = join(&mut session, WireRole::Guest, active.token, 64);
    assert!(
        resumed.revision > slow.revision,
        "reconnect installs the latest state"
    );

    let (tx, mut rx) = mpsc::channel(2);
    let impossible = SessionToken::new([0; 16]);
    assert!(
        session
            .join(
                WireRole::Guest,
                Some(impossible),
                tx,
                CancellationToken::new()
            )
            .is_none(),
        "unknown token is rejected"
    );
    assert!(
        matches!(
            rx.try_recv().expect("invalid session error"),
            ServerMessage::Error {
                code: ErrorCode::InvalidSession,
                ..
            }
        ),
        "invalid sessions are reported privately"
    );
}

#[test]
fn diagnostics_keep_only_the_latest_outcomes_and_exclude_tokens() {
    let mut session = session();
    let mut client = join(&mut session, WireRole::Host, None, 64);
    for command_id in 1..=130 {
        session.command(client.id, request(command_id, None, Intent::ClearQueue));
        assert!(
            client.rx.try_recv().is_ok(),
            "client consumes each no-op receipt"
        );
    }
    let diagnostic = session.diagnostics();
    assert_eq!(
        diagnostic.recent.len(),
        128,
        "recent diagnostics are bounded"
    );
    assert_eq!(
        diagnostic.recent.first().map(|entry| entry.command_id),
        Some(3),
        "old diagnostics are evicted first"
    );
    assert_eq!(
        diagnostic.revision, client.revision,
        "a no-op leaves the snapshot revision intact"
    );
    let text = karaoke_protocol::encode_diagnostics(&diagnostic).expect("diagnostics serialize");
    let token = String::from(client.token.expect("issued token"));
    assert!(!text.contains(&token), "diagnostics exclude issued tokens");
}

#[test]
fn preset_picture_is_shared_by_tabs_and_survives_rename_and_reconnect() {
    let mut session = session();
    let mut guest = join(&mut session, WireRole::Guest, None, 64);
    let mut tab = join(&mut session, WireRole::Guest, guest.token, 64);
    session.command(
        guest.id,
        request(1, None, Intent::SelectPicture { picture: 2 }),
    );
    let revision = expect_event(&mut guest.rx);
    assert_eq!(expect_event(&mut tab.rx), revision);
    assert!(matches!(
        guest.rx.try_recv().unwrap(),
        ServerMessage::Accepted { .. }
    ));
    session.command(
        guest.id,
        request(
            2,
            None,
            Intent::RenameSelf {
                name: "Singer".to_owned(),
            },
        ),
    );
    let revision = expect_event(&mut guest.rx);
    assert_eq!(expect_event(&mut tab.rx), revision);
    session.disconnect(guest.id);
    let resumed = join(&mut session, WireRole::Guest, guest.token, 64);
    assert_eq!(resumed.snapshot.singers[0].picture, Some(2));
    assert_eq!(resumed.snapshot.singers[0].name, "Singer");
    let other = join(&mut session, WireRole::Guest, None, 64);
    assert_eq!(
        other
            .snapshot
            .singers
            .iter()
            .find(|s| s.client_id == other.singer)
            .unwrap()
            .picture,
        None
    );
}
