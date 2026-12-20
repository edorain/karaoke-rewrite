//! Media library boundary for the home karaoke system.

mod catalog;
mod filesystem;

#[cfg(test)]
mod tests;

pub use catalog::Catalog;
pub use filesystem::{FileMediaStore, SongRename, SubtitleCandidate};

use std::{io, path::PathBuf};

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
    /// Returns the exact path to the song's parent folder relative to the library root.
    #[must_use]
    pub fn folder(&self) -> &str {
        self.id
            .as_str()
            .rsplit_once('/')
            .map_or("", |(folder, _)| folder)
    }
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
