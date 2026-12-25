//! Loudness outlines of the current load for the phone seek tracks.

use karaoke_core::SongId;
use karaoke_protocol::{ServerMessage, VERSION, WireAudioMode};
use tracing::debug;

use super::Session;

impl Session {
    /// Outlines of each measured audio variant of the current load, once the
    /// player has reported its duration.
    pub(super) fn waveform_snapshot(&self) -> Vec<ServerMessage> {
        let Some(current) = self.state.current() else {
            return Vec::new();
        };
        let token = current.play_token;
        if self.seek_duration_ms(token).is_none() {
            return Vec::new();
        }
        [WireAudioMode::Original, WireAudioMode::Instrumental]
            .into_iter()
            .filter_map(|mode| {
                Some(ServerMessage::Waveform {
                    protocol_version: VERSION,
                    play_token: token.get(),
                    mode,
                    peaks: self.measured_waveform(&current.entry.song, mode)?,
                })
            })
            .collect()
    }

    /// Sends the current outlines to every connection when `song` is current.
    pub(super) fn publish_waveforms(&mut self, song: &SongId) {
        if self
            .state
            .current()
            .is_none_or(|current| &current.entry.song != song)
        {
            return;
        }
        let frames = self.waveform_snapshot();
        if frames.is_empty() {
            return;
        }
        debug!(
            song_id = song.as_str(),
            variants = frames.len(),
            "waveforms published"
        );
        let dropped: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, client)| {
                frames
                    .iter()
                    .any(|frame| client.outbound.try_send(frame.clone()).is_err())
            })
            .map(|(&id, _)| id)
            .collect();
        for id in dropped {
            self.disconnect(id);
        }
    }
}
