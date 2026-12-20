use std::io;

use karaoke_core::SubtitleChoice;
use serde_json::{Value, json};

use super::MpvPlayer;

/// A subtitle track reported by the loaded playback engine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubtitleTrack {
    /// Engine track identifier.
    pub id: u32,
    /// Display label derived from the track metadata.
    pub label: String,
}

impl MpvPlayer {
    /// Reads available subtitle tracks and the confirmed selection.
    ///
    /// # Errors
    /// Returns an error if the engine cannot report the track list.
    pub fn subtitles(&mut self) -> io::Result<(Vec<SubtitleTrack>, SubtitleChoice)> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let data = self
            .runtime
            .block_on(engine.exchange(json!(["get_property", "track-list"])))?;
        parse_tracks(&data)
    }

    pub(super) fn select_subtitle(&mut self, choice: SubtitleChoice) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let sid = if choice.get() == 0 {
            json!("no")
        } else {
            json!(choice.get())
        };
        self.runtime
            .block_on(engine.exchange(json!(["set_property", "sid", sid])))?;
        let (_, confirmed) = self.subtitles()?;
        if confirmed != choice {
            return Err(io::Error::other(
                "mpv did not select the requested subtitle track",
            ));
        }
        Ok(())
    }
}

fn parse_tracks(data: &Value) -> io::Result<(Vec<SubtitleTrack>, SubtitleChoice)> {
    let tracks = data.as_array().ok_or(io::ErrorKind::InvalidData)?;
    let mut subtitles = Vec::new();
    let mut selected = SubtitleChoice::default();
    for track in tracks
        .iter()
        .filter(|track| track.get("type").and_then(Value::as_str) == Some("sub"))
    {
        let id = track
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
            .filter(|id| *id != 0)
            .ok_or(io::ErrorKind::InvalidData)?;
        if track.get("selected").and_then(Value::as_bool) == Some(true) {
            selected = SubtitleChoice::new(id);
        }
        let label = ["title", "lang"]
            .iter()
            .filter_map(|key| track.get(*key).and_then(Value::as_str))
            .map(|label| {
                label
                    .chars()
                    .filter(|character| !character.is_control())
                    .take(80)
                    .collect::<String>()
            })
            .find(|label| !label.trim().is_empty())
            .unwrap_or_else(|| format!("Track {id}"));
        subtitles.push(SubtitleTrack { id, label });
    }
    // A bounded IPC response already limits the number of available tracks.
    Ok((subtitles, selected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_titles_fall_back_to_language_and_then_track_number() {
        let tracks = json!([
            {"type":"sub","id":1_u32,"title":"","lang":"eng"},
            {"type":"sub","id":2_u32,"title":"\n","lang":" "},
        ]);
        let (tracks, _) = parse_tracks(&tracks).unwrap();
        assert_eq!(tracks[0].label, "eng");
        assert_eq!(tracks[1].label, "Track 2");
    }

    #[test]
    fn reports_only_subtitles_and_the_confirmed_track() {
        let tracks = json!([
            {"type":"audio","id":1_u32,"selected":true},
            {"type":"sub","id":1_u32,"lang":"eng"},
            {"type":"sub","id":2_u32,"title":"歌詞","selected":true}
        ]);
        let (tracks, selected) = parse_tracks(&tracks).unwrap();
        assert_eq!(selected.get(), 2);
        assert_eq!(
            tracks,
            vec![
                SubtitleTrack {
                    id: 1,
                    label: "eng".into()
                },
                SubtitleTrack {
                    id: 2,
                    label: "歌詞".into()
                }
            ]
        );
        assert_eq!(parse_tracks(&json!([])).unwrap().1.get(), 0);
    }
}
