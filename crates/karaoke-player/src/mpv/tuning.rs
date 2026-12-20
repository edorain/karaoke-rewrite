use std::io;

use karaoke_core::PitchTempoChange;
use serde_json::json;

use super::MpvPlayer;

impl MpvPlayer {
    /// Changes one audio setting on the active generation.
    ///
    /// Neutral pitch removes the filter entirely. Normal tempo uses mpv's
    /// default playback rate and does not need a time-stretch filter.
    ///
    /// # Errors
    /// Returns an error if the engine rejects the adjustment.
    pub fn tune(&mut self, change: PitchTempoChange) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        match change {
            PitchTempoChange::Pitch(pitch) => {
                let loudness = engine.loudness.clone();
                self.runtime
                    .block_on(engine.filters(pitch, loudness.as_deref()))?;
                engine.pitch = pitch;
            }
            PitchTempoChange::Tempo(tempo) => {
                self.runtime.block_on(engine.exchange(json!([
                    "set_property",
                    "speed",
                    f64::from(tempo.get()) / 100.0_f64
                ])))?;
            }
        }
        Ok(())
    }
}
