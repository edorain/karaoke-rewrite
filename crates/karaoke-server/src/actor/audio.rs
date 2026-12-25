use karaoke_core::{PlayToken, Playback, PlaybackObservation, SongId};
use karaoke_protocol::{
    ServerMessage, VERSION, WireAudioMode, WireInstrumentalStatus, WireRejection,
};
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
    /// The participant who asked for the switch in flight, or `None` when the session switched
    /// to the preferred Instrumental by itself.
    pending: Option<(Option<ConnectionId>, WireAudioMode)>,
    /// The load the session last switched to Instrumental by itself, so a failure is not retried.
    automatic: Option<PlayToken>,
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
            preference: self.audio.preference,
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
        // Instrumental could not be opened at startup, so this load stays on Original.
        self.audio.automatic = Some(token);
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
            if self.audio.preference != mode {
                self.audio.preference = mode;
                self.publish_audio();
            }
            return Ok(());
        }
        let current = self.state.current().ok_or(WireRejection::Stale)?;
        let song: &SongId = &current.entry.song;
        if mode == WireAudioMode::Instrumental && !self.instrumentals.ready(song) {
            // An instrumental still being prepared is remembered as the preference, and the
            // session switches to it by itself once it is ready.
            if !self.instrumentals.configured()
                || self.instrumentals.status(song) == Some(WireInstrumentalStatus::Failed)
            {
                return Err(WireRejection::AudioUnavailable);
            }
            self.audio.preference = mode;
            self.publish_audio();
            return Ok(());
        }
        worker
            .try_send(AudioRequest { token, mode })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
                mpsc::error::TrySendError::Closed(_) => WireRejection::AudioUnavailable,
            })?;
        self.audio.pending = Some((Some(connection), mode));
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
            if let Some(connection) = connection
                && self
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

    /// Switches the current load to Instrumental once it is ready while Instrumental is the
    /// shared preference. Each load is tried once, so a failed switch stays on Original.
    pub(super) fn switch_to_preferred_audio(&mut self) {
        let Some(worker) = self.audio.worker.as_ref() else {
            return;
        };
        let Some(current) = self.state.current() else {
            return;
        };
        let token = current.play_token;
        if self.audio.preference != WireAudioMode::Instrumental
            || self.audio.mode != WireAudioMode::Original
            || self.audio.pending.is_some()
            || self.audio.starting_instrumental
            || self.audio.automatic == Some(token)
            || !matches!(
                self.state.playback(),
                Playback::Playing { .. } | Playback::Paused { .. }
            )
            || !self.instrumentals.ready(&current.entry.song)
        {
            return;
        }
        let request = AudioRequest {
            token,
            mode: WireAudioMode::Instrumental,
        };
        if worker.try_send(request).is_err() {
            debug!(
                play_token = token.get(),
                "automatic instrumental switch deferred"
            );
            return;
        }
        self.audio.automatic = Some(token);
        self.audio.pending = Some((None, WireAudioMode::Instrumental));
        self.publish_audio();
    }

    pub(super) fn publish_audio(&mut self) {
        if let Some(frame) = self.audio_snapshot() {
            self.broadcast_feature(&frame);
        }
    }
}
