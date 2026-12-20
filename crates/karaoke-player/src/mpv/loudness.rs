use std::io;

use karaoke_core::Semitones;
use serde_json::json;

use super::{Engine, MpvPlayer};

impl MpvPlayer {
    /// Confirms the selected track is the first internal audio stream measured by `FFmpeg`.
    ///
    /// # Errors
    /// Returns an error if the engine cannot report its audio tracks.
    pub fn primary_audio_selected(&mut self) -> io::Result<bool> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let tracks = self
            .runtime
            .block_on(engine.exchange(json!(["get_property", "track-list"])))?;
        Ok(tracks
            .as_array()
            .into_iter()
            .flatten()
            .filter(|track| {
                track.get("type").and_then(serde_json::Value::as_str) == Some("audio")
                    && track.get("external").and_then(serde_json::Value::as_bool) != Some(true)
            })
            .min_by_key(|track| track.get("ff-index").and_then(serde_json::Value::as_u64))
            .is_some_and(|track| {
                track.get("selected").and_then(serde_json::Value::as_bool) == Some(true)
            }))
    }

    /// Applies a precomputed one-second gain envelope, or removes leveling.
    ///
    /// # Errors
    /// Returns an error if the engine cannot install the audio filters.
    pub fn set_loudness(&mut self, gains: Option<&[i32]>) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let graph = gains.map(graph).transpose()?;
        self.runtime
            .block_on(engine.filters(engine.pitch, graph.as_deref()))?;
        engine.loudness = graph;
        Ok(())
    }
}

impl Engine {
    pub(super) async fn filters(
        &mut self,
        pitch: Semitones,
        loudness: Option<&str>,
    ) -> io::Result<()> {
        let mut filters = Vec::new();
        if pitch != Semitones::NEUTRAL {
            let factor = (f64::from(pitch.get()) / 12.0_f64).exp2();
            filters.push(format!("@karaoke-pitch:rubberband=pitch-scale={factor}"));
        }
        if let Some(graph) = loudness {
            filters.push(format!("@karaoke-loudness:lavfi=[{graph}]"));
        }
        self.exchange(json!(["af", "set", filters.join(",")]))
            .await?;
        Ok(())
    }
}

fn graph(gains: &[i32]) -> io::Result<String> {
    if gains.is_empty()
        || gains
            .iter()
            .any(|gain| !(-12_000_i32..=6_000_i32).contains(gain))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let expression = piece(gains, 0, gains.len().saturating_sub(1))?;
    Ok(format!(
        "volume='pow(10,({expression})/20)':eval=frame,aresample=192000,alimiter=limit=0.794328:level=false:latency=true,aresample=48000"
    ))
}

fn piece(gains: &[i32], lo: usize, hi: usize) -> io::Result<String> {
    let first = *gains.get(lo).ok_or(io::ErrorKind::InvalidInput)?;
    let last = *gains.get(hi).ok_or(io::ErrorKind::InvalidInput)?;
    let db = f64::from(first) / 1_000.0_f64;
    if lo == hi {
        return Ok(format!("{db:.3}"));
    }
    if hi.saturating_sub(lo) == 1 {
        let delta = f64::from(last.saturating_sub(first)) / 1_000.0_f64;
        return Ok(format!(
            "({db:.3}+({delta:.3})*clip(t-{},0,1))",
            lo.saturating_add(1)
        ));
    }
    let mid = lo.saturating_add(hi.saturating_sub(lo) / 2);
    Ok(format!(
        "if(lt(t,{}),{},{})",
        mid.saturating_add(1),
        piece(gains, lo, mid)?,
        piece(gains, mid, hi)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_interpolates_in_media_time_and_limits_peaks() {
        let graph = graph(&[6_000_i32, 0_i32, -12_000_i32]).expect("valid gain points");
        assert!(graph.contains(
            "if(lt(t,2),(6.000+(-6.000)*clip(t-1,0,1)),(0.000+(-12.000)*clip(t-2,0,1)))"
        ));
        assert!(graph.contains("alimiter=limit=0.794328:level=false:latency=true"));
        assert!(super::graph(&[]).is_err());
        assert!(super::graph(&[6_001_i32]).is_err());
    }
}
