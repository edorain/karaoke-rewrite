use std::time::Duration;

use karaoke_core::PlayToken;
use karaoke_protocol::{ServerMessage, VERSION, WireRejection};
use tokio::sync::mpsc;
use tracing::debug;

use super::{ConnectionId, Session};
use crate::player_worker::SeekRequest;

#[derive(Default)]
pub(super) struct Seek {
    pub(super) worker: Option<mpsc::Sender<SeekRequest>>,
    range: Option<(PlayToken, u64)>,
}

impl Session {
    pub(super) fn seek_snapshot(&self) -> Option<ServerMessage> {
        let (token, duration_ms) = self.seek.range?;
        (self.state.current()?.play_token == token).then_some(ServerMessage::SeekRange {
            protocol_version: VERSION,
            play_token: token.get(),
            duration_ms,
        })
    }

    pub(super) fn seek_duration_ms(&self, token: PlayToken) -> Option<u64> {
        self.seek
            .range
            .filter(|(generation, _)| *generation == token)
            .map(|(_, duration_ms)| duration_ms)
    }

    pub(super) fn seek_duration(&mut self, token: PlayToken, length: Duration) {
        if self.seek.worker.is_none()
            || self
                .state
                .current()
                .is_none_or(|current| current.play_token != token)
        {
            return;
        }
        let Ok(duration_ms) = u32::try_from(length.as_millis()) else {
            return;
        };
        let duration_ms = u64::from(duration_ms);
        if duration_ms == 0 || self.seek.range == Some((token, duration_ms)) {
            return;
        }
        self.seek.range = Some((token, duration_ms));
        debug!(play_token = token.get(), duration_ms, "seek range updated");
        if let Some(frame) = self.seek_snapshot() {
            let dropped: Vec<_> = self
                .connections
                .iter()
                .filter(|(_, client)| client.outbound.try_send(frame.clone()).is_err())
                .map(|(&id, _)| id)
                .collect();
            for id in dropped {
                self.disconnect(id);
            }
        }
    }

    pub(super) fn request_seek(
        &self,
        connection: ConnectionId,
        token: PlayToken,
        position_ms: u64,
    ) -> Result<(), WireRejection> {
        let (_, duration_ms) = self
            .seek
            .range
            .filter(|(generation, _)| *generation == token)
            .ok_or(WireRejection::InvalidPlaybackState)?;
        if position_ms >= duration_ms {
            return Err(WireRejection::InvalidCommand);
        }
        let worker = self
            .seek
            .worker
            .as_ref()
            .ok_or(WireRejection::InvalidPlaybackState)?;
        worker
            .try_send(SeekRequest {
                connection,
                token,
                position: Duration::from_millis(position_ms),
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
                mpsc::error::TrySendError::Closed(_) => WireRejection::InvalidPlaybackState,
            })
    }

    pub(super) fn seek_failed(&mut self, request: SeekRequest) {
        if self
            .state
            .current()
            .is_some_and(|current| current.play_token == request.token)
            && self
                .connections
                .get(&request.connection)
                .is_some_and(|client| {
                    client
                        .outbound
                        .try_send(ServerMessage::SeekFailed {
                            protocol_version: VERSION,
                            play_token: request.token.get(),
                        })
                        .is_err()
                })
        {
            self.disconnect(request.connection);
        }
    }
}
