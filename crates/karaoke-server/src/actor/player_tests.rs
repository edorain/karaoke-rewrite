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

mod seek {
    use std::time::Duration;

    use karaoke_core::PlayToken;
    use karaoke_protocol::{ServerMessage, WireEvent, WireRejection};

    use super::*;
    use crate::{actor::ConnectionId, player_worker::SeekRequest};

    struct Scenario {
        session: Session,
        worker: mpsc::Receiver<SeekRequest>,
        host: ConnectionId,
        host_frames: mpsc::Receiver<ServerMessage>,
        guest: ConnectionId,
        guest_frames: mpsc::Receiver<ServerMessage>,
        token: PlayToken,
    }

    impl Scenario {
        fn loading() -> Self {
            let song = SongId::new("song.mp4".into()).unwrap();
            let mut session = Session::new(BTreeSet::from([song]));
            let (sender, worker) = mpsc::channel(1);
            session.seek.worker = Some(sender);
            let (host, host_frames) = join(&mut session, WireRole::Host);
            let (guest, guest_frames) = join(&mut session, WireRole::Guest);
            session.command(
                host,
                request(
                    1,
                    Intent::AddToQueue {
                        song_id: "song.mp4".into(),
                    },
                ),
            );
            let token = session.state.current().unwrap().play_token;
            Self {
                session,
                worker,
                host,
                host_frames,
                guest,
                guest_frames,
                token,
            }
        }

        fn seek(&mut self, client: ConnectionId, id: u64, position_ms: u64) {
            self.session.command(
                client,
                request(
                    id,
                    Intent::Seek {
                        play_token: self.token.get(),
                        position_ms,
                    },
                ),
            );
        }

        fn loaded(&mut self) {
            self.session
                .player_observed(PlaybackObservation::Loaded(self.token));
        }

        fn duration(&mut self) {
            self.session
                .seek_duration(self.token, Duration::from_secs(20));
        }
    }

    fn join(
        session: &mut Session,
        role: WireRole,
    ) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
        let (tx, rx) = mpsc::channel(64);
        (
            session
                .join(role, None, tx, CancellationToken::new())
                .unwrap(),
            rx,
        )
    }

    const fn request(command_id: u64, command: Intent) -> ReceiptRequest {
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        }
    }

    fn rejected(frames: &mut mpsc::Receiver<ServerMessage>, id: u64, reason: WireRejection) {
        assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(frame,
            ServerMessage::Rejected { command_id, reason: received, .. } if command_id == id && received == reason)));
    }

    #[test]
    fn seeking_requires_current_loaded_generation_and_valid_range_for_both_roles() {
        let mut scenario = Scenario::loading();
        scenario.seek(scenario.host, 2, 5_000);
        scenario.loaded();
        scenario.seek(scenario.guest, 1, 5_000);
        scenario.seek(scenario.host, 3, 5_000);
        scenario.duration();
        scenario.seek(scenario.host, 4, 20_000);
        assert!(scenario.worker.try_recv().is_err());
        rejected(
            &mut scenario.guest_frames,
            1,
            WireRejection::InvalidPlaybackState,
        );
        rejected(
            &mut scenario.host_frames,
            2,
            WireRejection::InvalidPlaybackState,
        );
        rejected(
            &mut scenario.host_frames,
            3,
            WireRejection::InvalidPlaybackState,
        );
        rejected(&mut scenario.host_frames, 4, WireRejection::InvalidCommand);
        scenario.seek(scenario.guest, 5, 7_000);
        let work = scenario.worker.try_recv().unwrap();
        assert_eq!(
            (work.connection, work.position),
            (scenario.guest, Duration::from_secs(7))
        );

        scenario
            .session
            .command(scenario.host, request(6, Intent::Restart));
        scenario.duration();
        scenario.seek(scenario.guest, 7, 5_000);
        assert!(scenario.worker.try_recv().is_err());
        rejected(&mut scenario.guest_frames, 7, WireRejection::Stale);
        assert!(scenario.session.seek_snapshot().is_none());
    }

    #[test]
    fn seek_range_reaches_guests_live_and_on_join() {
        let mut scenario = Scenario::loading();
        scenario.loaded();
        scenario.duration();
        assert!(std::iter::from_fn(|| scenario.guest_frames.try_recv().ok()).any(|frame| matches!(frame,
            ServerMessage::SeekRange { play_token, duration_ms: 20_000, .. } if play_token == scenario.token.get())));
        let (_, mut frames) = join(&mut scenario.session, WireRole::Guest);
        assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(frame,
            ServerMessage::SeekRange { play_token, duration_ms: 20_000, .. } if play_token == scenario.token.get())));
    }

    #[test]
    fn host_seek_deduplicates_and_shares_only_observed_paused_position() {
        let mut scenario = Scenario::loading();
        scenario.loaded();
        scenario.duration();
        scenario
            .session
            .command(scenario.host, request(2, Intent::Pause));
        let before = scenario.session.state.revision();
        scenario.seek(scenario.host, 3, 5_000);
        let work = scenario.worker.try_recv().unwrap();
        scenario.seek(scenario.host, 3, 5_000);
        assert!(scenario.worker.try_recv().is_err());
        scenario.seek(scenario.host, 4, 9_000);
        scenario.seek(scenario.host, 5, 8_000);
        rejected(&mut scenario.host_frames, 5, WireRejection::Busy);
        assert_eq!(
            (work.token, work.position),
            (scenario.token, Duration::from_secs(5))
        );
        assert_eq!(scenario.session.state.revision(), before);
        assert_eq!(
            scenario.session.state.playback().position(),
            Some(Duration::ZERO)
        );

        scenario
            .session
            .player_observed(PlaybackObservation::Position {
                token: work.token,
                elapsed: work.position,
            });
        for frames in [&mut scenario.host_frames, &mut scenario.guest_frames] {
            assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(frame,
                ServerMessage::Event { events, .. } if events == [WireEvent::PlaybackPosition { position_ms: 5_000 }])));
        }
        assert!(matches!(
            scenario.session.state.playback(),
            karaoke_core::Playback::Paused { .. }
        ));
        let (_, mut frames) = join(&mut scenario.session, WireRole::Host);
        assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(frame,
            ServerMessage::SeekRange { play_token, duration_ms: 20_000, .. } if play_token == work.token.get())));
        scenario.session.seek_failed(work);
        assert!(
            std::iter::from_fn(|| scenario.host_frames.try_recv().ok())
                .any(|frame| matches!(frame, ServerMessage::SeekFailed { .. }))
        );
        assert!(
            !std::iter::from_fn(|| scenario.guest_frames.try_recv().ok())
                .any(|frame| matches!(frame, ServerMessage::SeekFailed { .. }))
        );
    }
}
