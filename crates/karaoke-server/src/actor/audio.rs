use karaoke_core::{PlayToken, SongId};
use karaoke_protocol::{ServerMessage, VERSION, WireAudioMode, WireRejection};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{ConnectionId, Session};
use crate::player_worker::AudioRequest;

#[derive(Default)]
pub(super) struct Audio {
    worker: Option<mpsc::Sender<AudioRequest>>,
    mode: WireAudioMode,
    pending: Option<(ConnectionId, WireAudioMode)>,
}

impl Session {
    pub(super) fn configure_audio(&mut self, worker: mpsc::Sender<AudioRequest>) {
        self.audio.worker = Some(worker);
    }

    pub(super) fn audio_snapshot(&self) -> Option<ServerMessage> {
        self.audio.worker.as_ref()?;
        Some(ServerMessage::AudioSelection {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            mode: self.audio.mode,
            switching: self.audio.pending.is_some(),
        })
    }

    pub(super) fn reset_audio(&mut self) {
        self.audio.mode = WireAudioMode::Original;
        self.audio.pending = None;
        self.publish_audio();
    }

    pub(super) fn request_audio(
        &mut self,
        connection: ConnectionId,
        token: PlayToken,
        mode: WireAudioMode,
    ) -> Result<(), WireRejection> {
        let worker = self
            .audio
            .worker
            .as_ref()
            .ok_or(WireRejection::AudioUnavailable)?;
        if self.audio.pending.is_some() {
            return Err(WireRejection::Busy);
        }
        if mode == self.audio.mode {
            return Ok(());
        }
        let current = self.state.current().ok_or(WireRejection::Stale)?;
        let song: &SongId = &current.entry.song;
        if mode == WireAudioMode::Instrumental && !self.instrumentals.ready(song) {
            return Err(WireRejection::AudioUnavailable);
        }
        worker
            .try_send(AudioRequest { token, mode })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
                mpsc::error::TrySendError::Closed(_) => WireRejection::AudioUnavailable,
            })?;
        self.audio.pending = Some((connection, mode));
        self.publish_audio();
        Ok(())
    }

    pub(super) fn audio_finished(&mut self, token: PlayToken, mode: WireAudioMode, success: bool) {
        let current = self.state.current().map(|current| current.play_token);
        let Some((connection, _)) = self
            .audio
            .pending
            .filter(|&(_, expected)| current == Some(token) && mode == expected)
        else {
            debug!(
                play_token = token.get(),
                ?mode,
                "discarding stale audio result"
            );
            return;
        };
        self.audio.pending = None;
        if success {
            self.audio.mode = mode;
        }
        debug!(
            play_token = token.get(),
            ?mode,
            success,
            "audio request finished"
        );
        self.publish_audio();
        if !success {
            let failed = ServerMessage::AudioSwitchFailed {
                protocol_version: VERSION,
                play_token: token.get(),
            };
            if self
                .connections
                .get(&connection)
                .is_some_and(|client| client.outbound.try_send(failed).is_err())
            {
                warn!(
                    play_token = token.get(),
                    "audio failure notice could not be delivered"
                );
                self.disconnect(connection);
            }
        }
    }

    fn publish_audio(&mut self) {
        if let Some(frame) = self.audio_snapshot() {
            self.broadcast_instrumental(&frame);
        }
    }
}
