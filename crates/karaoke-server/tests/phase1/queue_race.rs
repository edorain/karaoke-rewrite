use karaoke_protocol::EntryView;
use karaoke_protocol::{Intent, ServerMessage, VERSION, WireEvent, WireRejection, WireRole};

use super::{Fixture, Peer, Peers, cold_join, expect_event, queue_songs};

#[tokio::test]
async fn simultaneous_queue_edits_converge_at_one_revision() {
    let mut fixture = Fixture::start().await;
    let mut peers = cold_join(&fixture).await;
    let [beta, gamma] = queue_songs(&mut fixture, &mut peers).await;
    let base = peers.host.revision;
    compete(&mut peers, &gamma).await;
    let Peers {
        mut host,
        mut first,
        mut second,
        mut tab,
    } = peers;
    // The passive tab identifies which competing command the actor committed first.
    let events = tab.event().await;
    let winner = match events.as_slice() {
        [
            WireEvent::EntryReordered {
                entry_id,
                after: None,
            },
        ] if *entry_id == gamma.entry_id => 21,
        [WireEvent::EntryRemoved { entry_id }] if *entry_id == gamma.entry_id => 22,
        [WireEvent::EntryAdded { entry }] if entry.singer_id == second.id => 23,
        _ => panic!("unexpected first queue change: {events:?}"),
    };
    let revision = base.checked_add(1).expect("bounded scenario revision");
    expect_event(&mut [&mut host, &mut first, &mut second], &events).await;
    check_receipts(
        [(21, &mut host), (22, &mut first), (23, &mut second)],
        winner,
        revision,
    )
    .await;
    let (_, snapshot) = tab.rejoin(fixture.guest, WireRole::Guest).await;
    assert_eq!(snapshot.revision, revision, "only one edit committed");
    let actual: Vec<_> = snapshot
        .state
        .pending
        .iter()
        .map(|entry| entry.entry_id)
        .collect();
    let expected = match events.as_slice() {
        [WireEvent::EntryAdded { entry }] => vec![beta.entry_id, gamma.entry_id, entry.entry_id],
        [WireEvent::EntryRemoved { .. }] => vec![beta.entry_id],
        _ => vec![gamma.entry_id, beta.entry_id],
    };
    assert_eq!(
        actual, expected,
        "snapshot and the shared event imply the same order"
    );
    fixture.stop().await;
}

async fn compete(peers: &mut Peers, gamma: &EntryView) {
    tokio::join!(
        peers.host.command(
            21,
            Intent::Reorder {
                entry: gamma.entry_id,
                after: None
            }
        ),
        peers.first.command(
            22,
            Intent::RemoveOwnEntry {
                entry: gamma.entry_id
            }
        ),
        peers.second.command(
            23,
            Intent::AddToQueue {
                song_id: "first.mp4".to_owned()
            }
        ),
    );
}

async fn check_receipts(peers: [(u64, &mut Peer); 3], winner: u64, revision: u64) {
    for (command_id, peer) in peers {
        let expected = if winner == command_id {
            ServerMessage::Accepted {
                protocol_version: VERSION,
                command_id,
                revision,
            }
        } else {
            ServerMessage::Rejected {
                protocol_version: VERSION,
                command_id,
                reason: WireRejection::Stale,
            }
        };
        assert_eq!(
            peer.receipt().await,
            expected,
            "each origin sees only its own receipt"
        );
    }
}
