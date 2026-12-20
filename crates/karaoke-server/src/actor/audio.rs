use karaoke_core::{PlayToken, PlaybackObservation, SongId};
use karaoke_protocol::{ServerMessage, VERSION, WireAudioMode, WireRejection};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{ConnectionId, Session};
use crate::player_worker::AudioRequest;

#[derive(Default)]
pub(super) struct Audio {
    worker: Option<mpsc::Sender<AudioRequest>>,
    mode: WireAudioMode,
    preference: WireAudioMode,
    pub(super) starting_instrumental: bool,
    pending: Option<(ConnectionId, WireAudioMode)>,
}

impl Audio {
    pub(super) const fn mode(&self) -> WireAudioMode {
        self.mode
    }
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
        self.audio.starting_instrumental = self.audio.preference == WireAudioMode::Instrumental
            && self
                .state
                .current()
                .is_some_and(|current| self.instrumentals.ready(&current.entry.song));
    }

    pub(super) fn startup_audio_loaded(&mut self, token: PlayToken, mode: WireAudioMode) {
        if !self.audio.starting_instrumental
            || self
                .state
                .current()
                .is_none_or(|current| current.play_token != token)
        {
            debug!(
                play_token = token.get(),
                ?mode,
                "discarding stale startup audio result"
            );
            return;
        }
        self.audio.starting_instrumental = false;
        self.audio.mode = mode;
        self.reset_normalization();
        self.update_normalization();
        self.publish_audio();
        self.player_observed(PlaybackObservation::Loaded(token));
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
            self.audio.preference = mode;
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
            self.audio.preference = mode;
            self.reset_normalization();
            self.update_normalization();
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

    pub(super) fn publish_audio(&mut self) {
        if let Some(frame) = self.audio_snapshot() {
            self.broadcast_feature(&frame);
        }
    }
}
