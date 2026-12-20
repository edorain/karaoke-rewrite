use std::{
    fs::File,
    io::{self, Read as _},
    os::fd::AsRawFd as _,
    path::Path,
    time::Duration,
};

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
    /// Attaches a bounded UTF-8 local subtitle opened by the library.
    ///
    /// # Errors
    /// Returns an error if the file is unusable or mpv cannot attach it.
    pub fn add_local_subtitle(&mut self, name: &str, file: &File) -> io::Result<u32> {
        const LIMIT: u64 = 1024 * 1024;
        let mut text = String::new();
        file.try_clone()?
            .take(LIMIT.saturating_add(1))
            .read_to_string(&mut text)?;
        if text.trim().is_empty()
            || text.contains('\0')
            || u64::try_from(text.len()).map_err(io::Error::other)? > LIMIT
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let format = match Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("srt") => "srt",
            Some("vtt") => "webvtt",
            Some("ass" | "ssa") => "ass",
            Some("lrc") => "lrc",
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        if !has_timed_cue(format, &text) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (previous, _) = self.subtitles()?;
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let retained = file.try_clone()?;
        let path = format!("/proc/{}/fd/{}", std::process::id(), retained.as_raw_fd());
        engine.subtitle_files.push(retained);
        self.runtime.block_on(engine.exchange(json!([
            "set_property",
            "options/demuxer-lavf-format",
            format
        ])))?;
        let loaded = self.runtime.block_on(engine.exchange(json!([
            "sub-add",
            path,
            "auto",
            subtitle_label(name)
        ])));
        self.runtime.block_on(engine.exchange(json!([
            "set_property",
            "options/demuxer-lavf-format",
            ""
        ])))?;
        loaded?;
        let (tracks, _) = self.subtitles()?;
        tracks
            .into_iter()
            .find(|track| !previous.iter().any(|old| old.id == track.id))
            .map(|track| track.id)
            .ok_or_else(|| io::Error::other("mpv did not attach the local subtitle"))
    }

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

// The format is forced when attaching a local track, so an empty demuxer
// stream may appear to load successfully. Require at least one usable cue first.
fn has_timed_cue(format: &str, text: &str) -> bool {
    match format {
        "srt" | "webvtt" => text
            .lines()
            .zip(text.lines().skip(1))
            .any(|(line, lyrics)| {
                let Some((start, end)) = line.split_once("-->") else {
                    return false;
                };
                end.split_ascii_whitespace()
                    .next()
                    .is_some_and(|end| cue_interval(start.trim(), end))
                    && !lyrics.trim().is_empty()
            }),
        "ass" => text.lines().any(|line| {
            let Some(dialogue) = line.trim_start().strip_prefix("Dialogue:") else {
                return false;
            };
            let mut fields = dialogue.splitn(10, ',').skip(1);
            let (Some(start), Some(end)) = (fields.next(), fields.next()) else {
                return false;
            };
            cue_interval(start.trim(), end.trim())
                && fields
                    .nth(6)
                    .is_some_and(|lyrics| !lyrics.trim().is_empty())
        }),
        "lrc" => text.lines().any(|line| {
            let mut remaining = line.trim_start();
            let mut timed = false;
            while let Some((stamp, rest)) = remaining
                .strip_prefix('[')
                .and_then(|part| part.split_once(']'))
            {
                if timestamp(stamp).is_none() {
                    return false;
                }
                timed = true;
                remaining = rest;
            }
            timed && !remaining.trim().is_empty()
        }),
        _ => false,
    }
}

fn cue_interval(start: &str, end: &str) -> bool {
    timestamp(start)
        .zip(timestamp(end))
        .is_some_and(|(start, end)| start < end)
}

fn timestamp(value: &str) -> Option<Duration> {
    let mut parts = value.rsplit(':');
    let seconds = parts.next()?.replace(',', ".").parse::<f64>().ok()?;
    if !(0.0_f64..60.0_f64).contains(&seconds) {
        return None;
    }
    let minutes = parts.next()?.parse::<u64>().ok()?;
    let hours = parts
        .next()
        .map_or(Some(0), |part| part.parse::<u64>().ok())?;
    if parts.next().is_some() {
        return None;
    }
    let whole = hours
        .checked_mul(3600)?
        .checked_add(minutes.checked_mul(60)?)?;
    Duration::from_secs(whole).checked_add(Duration::try_from_secs_f64(seconds).ok()?)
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

#[cfg(test)]
mod local_tests {
    use super::*;

    #[test]
    fn subtitle_input_requires_nonempty_timed_text_in_its_declared_format() {
        for (format, text) in [
            ("srt", "1\n00:00:01,000 --> 00:00:02,000\n歌詞\n"),
            ("webvtt", "WEBVTT\n\n00:01.000 --> 00:02.000\nLyrics\n"),
            (
                "ass",
                "[Events]\nDialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,歌詞",
            ),
            ("lrc", "[00:01.25][00:02.50]歌詞"),
        ] {
            assert!(has_timed_cue(format, text));
            assert!(!has_timed_cue(
                format,
                "#EXTM3U\nhttps://example.invalid/remote"
            ));
            assert!(!has_timed_cue(format, ""));
        }
        assert!(!has_timed_cue("srt", "00:00:01,000 --> 00:00:02,000\n\n"));
        assert!(!has_timed_cue("lrc", "[ar:Artist]\n[00:01.00]\n"));
        assert!(!has_timed_cue("lrc", "[bad:time]Lyrics"));
        assert!(!has_timed_cue(
            "webvtt",
            "WEBVTT\n\n00:03.000 --> 00:01.000\nLyrics"
        ));
    }
}

fn subtitle_label(name: &str) -> String {
    if name.starts_with(".karaoke-lrclib-")
        && let Some(id) = name
            .strip_suffix(".lrc")
            .and_then(|stem| stem.rsplit_once('-'))
            .map(|(_, id)| id)
    {
        return format!("LRCLIB: recording {id}");
    }
    if let Some((_, suffix)) = name.rsplit_once(".lrclib-")
        && let Some((id, _)) = suffix.split_once('-')
        && id.parse::<u64>().is_ok()
    {
        format!("LRCLIB: recording {id}")
    } else {
        format!("Local: {name}")
    }
}
