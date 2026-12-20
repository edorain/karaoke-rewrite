//! Media library boundary for the home karaoke system.

mod catalog;
mod filesystem;

#[cfg(test)]
mod tests;

pub use catalog::Catalog;
pub use filesystem::{FileMediaStore, SongRename, SubtitleCandidate};

use std::{io, path::PathBuf};

use camino::Utf8Path;
use karaoke_core::SongId;

/// A catalog entry with its preserved original title.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Song {
    /// Stable path-based identity within this library.
    pub id: SongId,
    /// Title as shown to the singer.
    pub title: String,
}

impl Song {
    /// Builds an MP4 catalog entry from its path, interpreting the downloader's filename suffix.
    #[must_use]
    pub fn from_id(id: SongId) -> Option<Self> {
        let path = Utf8Path::new(id.as_str());
        if !path.extension()?.eq_ignore_ascii_case("mp4") {
            return None;
        }
        let stem = path.file_stem()?;
        let title = download_title(stem).unwrap_or(stem).to_owned();
        Some(Self { id, title })
    }

    /// Returns the exact path to the song's parent folder relative to the library root.
    #[must_use]
    pub fn folder(&self) -> &str {
        self.id
            .as_str()
            .rsplit_once('/')
            .map_or("", |(folder, _)| folder)
    }
}

fn download_title(stem: &str) -> Option<&str> {
    let (title, suffix) = stem.strip_suffix(']')?.rsplit_once(" [")?;
    let (video, options) = suffix.split_once(' ').unwrap_or((suffix, ""));
    if title.trim().is_empty()
        || video.len() != 11
        || !video
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        || !matches!(options, "" | "cc" | "360p" | "720p" | "360p cc" | "720p cc")
        || suffix.ends_with(' ')
    {
        return None;
    }
    Some(title)
}

/// A file skipped during a successful scan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanWarning {
    /// The filesystem path, including paths that cannot be represented as UTF-8.
    pub path: PathBuf,
    /// Reason the path was skipped.
    pub reason: ScanWarningReason,
}

/// Reasons for skipping paths in the local library.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanWarningReason {
    /// A filesystem operation failed for this path.
    Unreadable(io::ErrorKind),
    /// The path cannot be represented as UTF-8.
    NonUtf8,
    /// The path is a symbolic link.
    Symlink,
}

/// Replacement catalog and the warnings collected during a successful scan.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ScanReport {
    /// Songs available in the replacement catalog.
    pub songs: Vec<Song>,
    /// Skipped paths and their reasons.
    pub warnings: Vec<ScanWarning>,
}

/// Synchronous scanning boundary for the library worker.
pub trait MediaStore {
    /// Scans the library and returns a catalog replacement.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the root cannot be scanned.
    fn scan(&self) -> io::Result<ScanReport>;
}
