use std::io;

use serde::{Deserialize, Serialize};

/// A synchronized recording returned by LRCLIB.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LyricCandidate {
    /// Provider record ID.
    pub id: u64,
    /// Recording title.
    pub title: String,
    /// Recording artist.
    pub artist: String,
    /// Album or version.
    pub album: String,
    /// Recording length in milliseconds.
    pub duration_ms: u64,
}

/// Private lookup and installation progress.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricStatus {
    /// Provider search in progress.
    Searching,
    /// Search completed with candidate recordings.
    Results,
    /// No synchronized recording was found.
    Empty,
    /// Provider unavailable or invalid response.
    Failed,
    /// Provider request exceeded its time budget.
    Timeout,
    /// Provider data was malformed or too large.
    InvalidResponse,
    /// Provider asked the client to wait.
    RateLimited,
    /// Installing the selected recording.
    Installing,
    /// Track installed and selected.
    Selected,
    /// Track could not be installed or activated.
    InstallationFailed,
}

/// A validated candidate and its synchronized text, retained on the server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RetrievedLyrics {
    /// Candidate metadata.
    pub candidate: LyricCandidate,
    /// LRC text.
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProviderRecord {
    id: u64,
    track_name: String,
    artist_name: String,
    album_name: String,
    duration: f64,
    instrumental: bool,
    synced_lyrics: Option<String>,
}

/// Parses a bounded stable LRCLIB v1 search response.
///
/// # Errors
/// Returns an error for malformed or oversized responses.
pub fn decode_lyric_candidates(bytes: &[u8]) -> io::Result<Vec<RetrievedLyrics>> {
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let records: Vec<ProviderRecord> = serde_json::from_slice(bytes).map_err(io::Error::other)?;
    Ok(records
        .into_iter()
        .take(20)
        .filter_map(ProviderRecord::validate)
        .collect())
}

impl ProviderRecord {
    fn validate(self) -> Option<RetrievedLyrics> {
        let text = self.synced_lyrics?;
        if self.instrumental
            || self.id == 0
            || self.id > 9_007_199_254_740_991
            || !self.duration.is_finite()
            || self.duration <= 0.0_f64
            || [&self.track_name, &self.artist_name, &self.album_name]
                .iter()
                .any(|s| s.len() > 512 || s.chars().any(char::is_control))
            || !valid_lrc(&text)
        {
            return None;
        }
        Some(RetrievedLyrics {
            candidate: LyricCandidate {
                id: self.id,
                title: self.track_name,
                artist: self.artist_name,
                album: self.album_name,
                duration_ms: u64::try_from(
                    std::time::Duration::try_from_secs_f64(self.duration)
                        .ok()?
                        .as_millis(),
                )
                .ok()?,
            },
            text,
        })
    }
}

/// Checks that LRC contains valid timestamped lyric text within the local track limit.
#[must_use]
fn valid_lrc(text: &str) -> bool {
    if text.len() > 1024 * 1024
        || text
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return false;
    }
    let mut usable = false;
    for line in text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let mut remaining = line;
        let mut timed = false;
        while let Some((stamp, rest)) = remaining
            .strip_prefix('[')
            .and_then(|part| part.split_once(']'))
        {
            if valid_timestamp(stamp) {
                timed = true;
                remaining = rest;
            } else if !timed
                && rest.is_empty()
                && stamp.split_once(':').is_some_and(|(tag, _)| {
                    !tag.is_empty() && tag.bytes().all(|byte| byte.is_ascii_alphabetic())
                })
            {
                remaining = "";
                break;
            } else if !timed {
                return false;
            } else {
                break;
            }
        }
        if !timed && !remaining.is_empty() {
            return false;
        }
        usable |= timed && !remaining.trim().is_empty();
    }
    usable
}

fn valid_timestamp(time: &str) -> bool {
    time.split_once(':').is_some_and(|(minutes, seconds)| {
        minutes.parse::<u32>().is_ok()
            && seconds
                .parse::<f64>()
                .is_ok_and(|seconds| (0.0_f64..60.0_f64).contains(&seconds))
    })
}
