use std::io;

use karaoke_core::{PitchTempoChange, PracticeLoop};
use serde_json::json;

use super::MpvPlayer;

impl MpvPlayer {
    /// Changes one playback setting on the active generation.
    ///
    /// Neutral pitch removes the filter entirely. Normal tempo uses mpv's
    /// default playback rate and does not need a time-stretch filter.
    ///
    /// # Errors
    /// Returns an error if the engine rejects the adjustment.
    pub fn tune(&mut self, change: PitchTempoChange) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        match change {
            PitchTempoChange::Subtitle(choice) => self.select_subtitle(choice)?,
            PitchTempoChange::LyricOffset(_, offset) => {
                let seconds = f64::from(offset.get()) / 1000.0_f64;
                self.runtime.block_on(engine.exchange(json!([
                    "set_property",
                    "sub-delay",
                    seconds
                ])))?;
                let confirmed = self
                    .runtime
                    .block_on(engine.exchange(json!(["get_property", "sub-delay"])))?;
                if confirmed
                    .as_f64()
                    .is_none_or(|actual| (actual - seconds).abs() > 0.000_5_f64)
                {
                    return Err(io::Error::other(
                        "mpv did not apply the requested lyric offset",
                    ));
                }
            }
            PitchTempoChange::Pitch(pitch) => {
                let loudness = engine.loudness.clone();
                self.runtime
                    .block_on(engine.filters(pitch, loudness.as_deref()))?;
                engine.pitch = pitch;
            }
            PitchTempoChange::VideoOffset(offset) => {
                // mpv audio-delay is positive when audio is delayed relative to video.
                let seconds = -f64::from(offset.get()) / 1000.0_f64;
                self.runtime.block_on(engine.exchange(json!([
                    "set_property",
                    "audio-delay",
                    seconds
                ])))?;
                let confirmed = self
                    .runtime
                    .block_on(engine.exchange(json!(["get_property", "audio-delay"])))?;
                if confirmed
                    .as_f64()
                    .is_none_or(|actual| (actual - seconds).abs() > 0.000_5_f64)
                {
                    return Err(io::Error::other(
                        "mpv did not apply the requested video offset",
                    ));
                }
            }
            PitchTempoChange::Loop(range) => self.set_loop(range)?,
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

    /// Sets mpv's A-B loop to the practice loop, or turns it off.
    fn set_loop(&mut self, range: Option<PracticeLoop>) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let bounds = range.map_or_else(
            || [json!("no"), json!("no")],
            |range| {
                [
                    json!(f64::from(range.start_ms()) / 1000.0_f64),
                    json!(f64::from(range.end_ms()) / 1000.0_f64),
                ]
            },
        );
        for (property, value) in ["ab-loop-a", "ab-loop-b"].into_iter().zip(bounds) {
            self.runtime
                .block_on(engine.exchange(json!(["set_property", property, &value])))?;
            let confirmed = self
                .runtime
                .block_on(engine.exchange(json!(["get_property", property])))?;
            let applied = match (value.as_f64(), confirmed.as_f64()) {
                (Some(wanted), Some(actual)) => (actual - wanted).abs() <= 0.000_5_f64,
                (None, None) => confirmed.as_str() == Some("no"),
                _ => false,
            };
            if !applied {
                return Err(io::Error::other(
                    "mpv did not apply the requested practice loop",
                ));
            }
        }
        Ok(())
    }
}
