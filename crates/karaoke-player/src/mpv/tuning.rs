use std::io;

use karaoke_core::{PitchTempoChange, Semitones};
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
        let command = match change {
            PitchTempoChange::Pitch(Semitones::NEUTRAL) => json!(["af", "set", ""]),
            PitchTempoChange::Pitch(pitch) => {
                let factor = (f64::from(pitch.get()) / 12.0_f64).exp2();
                json!(["af", "set", format!("rubberband=pitch-scale={factor}")])
            }
            PitchTempoChange::Tempo(tempo) => {
                json!(["set_property", "speed", f64::from(tempo.get()) / 100.0_f64])
            }
        };
        self.runtime.block_on(engine.exchange(command))?;
        Ok(())
    }
}
