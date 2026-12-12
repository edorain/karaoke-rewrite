use std::collections::BTreeSet;

use karaoke_core::{PlaybackFailure, PlaybackObservation, SongId};
use karaoke_protocol::{Intent, WireRole};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ReceiptRequest, Session};
use crate::player_worker::{Desired, Mode};

#[test]
fn playback_failure_schedules_next_generation_and_ignores_old_end() {
    let song = SongId::new("song.mp4".to_owned()).expect("valid library path");
    let mut session = Session::new(BTreeSet::from([song.clone()]));
    let (desired, updates) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (outbound, _frames) = mpsc::channel(64);
    let guest = session
        .join(WireRole::Guest, None, outbound, CancellationToken::new())
        .expect("guest joins");

    for id in [1, 2] {
        session.command(
            guest,
            ReceiptRequest {
                command_id: id,
                expected_revision: None,
                command: Intent::AddToQueue {
                    song_id: song.as_str().to_owned(),
                },
            },
        );
    }
    let first = updates
        .borrow()
        .track
        .clone()
        .expect("queue head is scheduled");
    assert_eq!(first.mode, Mode::Loading, "worker receives a load intent");
    session.player_observed(PlaybackObservation::Loaded(first.token));
    assert_eq!(
        updates.borrow().track.as_ref().map(|track| track.mode),
        Some(Mode::Playing),
        "worker is told to start the loaded track"
    );

    session.player_observed(PlaybackObservation::Error {
        token: first.token,
        reason: PlaybackFailure::EngineExited,
    });
    let second = updates.borrow().track.clone().expect("next song scheduled");
    assert_ne!(
        first.entry, second.entry,
        "failure consumes exactly one queue entry"
    );
    assert!(
        second.token > first.token,
        "replacement gets a fresh engine generation"
    );

    session.player_observed(PlaybackObservation::Ended(first.token));
    assert_eq!(
        updates.borrow().track.as_ref(),
        Some(&second),
        "old observations do not alter the desired generation"
    );
}
