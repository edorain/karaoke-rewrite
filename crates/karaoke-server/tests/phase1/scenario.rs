use karaoke_protocol::{EntryView, Intent, PlaybackView, WireEvent, WireRejection, WireRole};

use self::fixture::{Fixture, Peer, add, expect_event};

mod admission;
mod fixture;
mod host_preview;
mod queue_race;

#[tokio::test]
async fn release_check_phase1_offline_two_guests() {
    offline_two_guests().await;
}

#[tokio::test]
#[ignore = "run the repeated offline session soak explicitly"]
async fn phase1_offline_session_soak() {
    for _ in 0_u8..32 {
        offline_two_guests().await;
    }
}

struct Peers {
    host: Peer,
    first: Peer,
    second: Peer,
    tab: Peer,
}

async fn offline_two_guests() {
    let mut fixture = Fixture::start().await;
    let mut peers = cold_join(&fixture).await;
    let [beta, gamma] = queue_songs(&mut fixture, &mut peers).await;
    let peers = check_permissions_and_reorder(&fixture, peers, &beta, &gamma).await;
    let mut peers = skip_and_reconnect(&mut fixture, peers, &beta, gamma).await;
    finish_queue(&mut fixture, &mut peers, beta).await;
    fixture.stop().await;
}

async fn cold_join(fixture: &Fixture) -> Peers {
    let (mut host, cold) = Peer::join(fixture.host, WireRole::Host, None, None).await;
    assert_eq!(
        cold.state.playback,
        PlaybackView::Idle,
        "cold start is idle"
    );
    assert!(
        cold.state.pending.is_empty(),
        "no previous queue is restored"
    );

    let (mut first, _) = Peer::join(fixture.guest, WireRole::Guest, None, None).await;
    let (second, joined) = Peer::join(fixture.guest, WireRole::Guest, None, None).await;
    assert_ne!(
        first.id, second.id,
        "guests sharing a peer address have distinct identities"
    );
    assert_ne!(
        first.token, second.token,
        "the two guests have different tokens"
    );
    let (tab, tab_start) = Peer::join(
        fixture.guest,
        WireRole::Guest,
        Some(first.token),
        Some(joined.revision),
    )
    .await;
    assert_eq!(
        tab.id, first.id,
        "a second tab shares the original identity"
    );
    assert_eq!(
        tab_start, joined,
        "the tab starts from the same state and revision"
    );
    host.through(joined.revision).await;
    first.through(joined.revision).await;
    Peers {
        host,
        first,
        second,
        tab,
    }
}

async fn queue_songs(fixture: &mut Fixture, peers: &mut Peers) -> [EntryView; 2] {
    let Peers {
        host,
        first,
        second,
        tab,
    } = peers;
    let alpha = add(first, &mut [second, tab, host], 1, "first.mp4").await;
    assert_eq!(
        alpha.singer_id, first.id,
        "the first singer owns the request"
    );
    fixture
        .play("first.mp4", &mut [first, second, tab, host])
        .await;

    let beta = add(second, &mut [first, tab, host], 2, "second.mp4").await;
    let gamma = add(tab, &mut [first, second, host], 3, "third.mp4").await;
    assert_eq!(
        beta.singer_id, second.id,
        "the second singer owns the request"
    );
    assert_eq!(
        gamma.singer_id, first.id,
        "the tab queues on behalf of the same singer"
    );
    [beta, gamma]
}

async fn check_permissions_and_reorder(
    fixture: &Fixture,
    peers: Peers,
    beta: &EntryView,
    gamma: &EntryView,
) -> Peers {
    let Peers {
        mut host,
        mut first,
        mut second,
        tab,
    } = peers;
    let reorder = Intent::Reorder {
        entry: gamma.entry_id,
        after: None,
    };
    for (id, intent) in [
        (10, reorder.clone()),
        (
            11,
            Intent::RemoveAnyEntry {
                entry: beta.entry_id,
            },
        ),
        (12, Intent::ClearQueue),
        (13, Intent::RescanLibrary),
        (
            14,
            Intent::RemoveOwnEntry {
                entry: beta.entry_id,
            },
        ),
    ] {
        first.reject(id, intent, WireRejection::Forbidden).await;
    }
    let (mut tab, before) = tab.rejoin(fixture.guest, WireRole::Guest).await;
    assert!(
        before.state.pending.iter().eq([beta, gamma]),
        "rejections leave queue order intact"
    );
    assert_eq!(
        before.revision, first.revision,
        "rejections leave revision intact"
    );

    let events = host
        .change(&mut [&mut first, &mut second, &mut tab], 4, reorder)
        .await;
    assert_eq!(
        events,
        [WireEvent::EntryReordered {
            entry_id: gamma.entry_id,
            after: None
        }],
        "host moves the intended request to the front"
    );
    Peers {
        host,
        first,
        second,
        tab,
    }
}

async fn skip_and_reconnect(
    fixture: &mut Fixture,
    peers: Peers,
    beta: &EntryView,
    gamma: EntryView,
) -> Peers {
    let Peers {
        mut host,
        mut first,
        second,
        tab,
    } = peers;
    tab.close().await;
    let (second_id, second_token, old_revision) = (second.id, second.token, second.revision);
    second.close().await;

    let skipped = host.change(&mut [&mut first], 5, Intent::Skip).await;
    assert_eq!(
        skipped,
        [WireEvent::PlaybackLoading {
            entry: gamma.clone()
        }],
        "skip loads the new head exactly once"
    );
    fixture
        .play("third.mp4", &mut [&mut first, &mut host])
        .await;
    let (second, after) = Peer::join(
        fixture.guest,
        WireRole::Guest,
        Some(second_token),
        Some(old_revision),
    )
    .await;
    assert_eq!(second.id, second_id, "reconnect retains singer identity");
    let (tab, synced) = Peer::join(
        fixture.guest,
        WireRole::Guest,
        Some(first.token),
        Some(first.revision),
    )
    .await;
    assert_eq!(
        after, synced,
        "reconnecting guests converge on identical server state"
    );
    assert_eq!(
        after.state.playback,
        PlaybackView::Playing {
            entry: gamma,
            position_ms: 0
        },
        "reconnect catches up during playback"
    );
    assert_eq!(
        after.state.pending,
        std::slice::from_ref(beta),
        "only the final song remains"
    );
    Peers {
        host,
        first,
        second,
        tab,
    }
}

async fn finish_queue(fixture: &mut Fixture, peers: &mut Peers, beta: EntryView) {
    let Peers {
        host,
        first,
        second,
        tab,
    } = peers;
    fixture.finish_track().await;
    expect_event(
        &mut [first, second, tab, host],
        &[WireEvent::PlaybackLoading { entry: beta }],
    )
    .await;
    fixture
        .play("second.mp4", &mut [first, second, tab, host])
        .await;
    fixture.finish_track().await;
    expect_event(&mut [first, second, tab, host], &[WireEvent::PlaybackIdle]).await;
    fixture.assert_idle();
}
