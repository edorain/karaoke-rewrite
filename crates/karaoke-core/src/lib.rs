//! Pure domain logic for the home karaoke system.

mod normalization;
mod playback;
mod queue;
mod tuning;
pub use normalization::{NormalizationParameter, NormalizationSettings};
pub use tuning::{
    LyricOffset, PitchTempoChange, PracticeLoop, Semitones, SubtitleChoice, Tempo, VideoOffset,
};

pub use playback::{Playback, PlaybackFailure, PlaybackObservation};
pub use queue::{
    Applied, ClientId, Command, Ctx, CurrentEntry, DisplayName, EntryId, Event, PendingEntry,
    Picture, QueueEntry, Rejection, Revision, Role, State, apply, apply_player_event,
    discard_download, install_download, register_singer, replace_catalog,
};

#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod playback_tests;
#[cfg(test)]
mod queue_tests;
#[cfg(test)]
mod state_view_tests;

/// A load generation supplied by the caller and echoed by the player.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PlayToken(u64);

impl PlayToken {
    /// Wraps the generation allocated for a player load.
    #[must_use]
    pub const fn new(generation: u64) -> Self {
        Self(generation)
    }

    /// Returns the generation number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A song's exact UTF-8 path relative to the library root.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SongId(String);

impl SongId {
    /// Validates a slash-separated relative path for the Linux library.
    ///
    /// Returns `None` for empty, dot, parent or NUL-containing components.
    /// The media store must still verify filesystem containment before access.
    #[must_use]
    pub fn new(path: String) -> Option<Self> {
        if path.contains('\0') || path.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return None;
        }
        Some(Self(path))
    }

    /// Returns the preserved path spelling.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Playback volume as a whole percentage from zero to 100.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Volume(u8);

impl Volume {
    /// The highest supported whole-percent setting.
    pub const MAX: Self = Self(100);

    /// Returns `None` when the supplied percentage exceeds 100.
    #[must_use]
    pub const fn new(percent: u8) -> Option<Self> {
        if percent <= 100 {
            Some(Self(percent))
        } else {
            None
        }
    }

    /// Returns the whole percentage.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::{SongId, Volume};

    #[test]
    fn song_ids_preserve_spelling_and_reject_unsafe_components() {
        let relative_path = "Music/夜の歌.MP4";
        let song = SongId::new(relative_path.to_owned()).expect("safe relative path");
        assert_eq!(
            song.as_str(),
            relative_path,
            "the original spelling is the ID"
        );

        for invalid in [
            "",
            "/",
            "/root/song.mp4",
            "./song.mp4",
            "x/../song.mp4",
            "x//song.mp4",
            "song.mp4/",
            "song\0.mp4",
        ] {
            assert!(
                SongId::new(invalid.to_owned()).is_none(),
                "invalid path: {invalid:?}"
            );
        }
    }

    #[test]
    fn volume_accepts_only_percentage_values() {
        assert_eq!(Volume::new(0).map(Volume::get), Some(0), "zero is allowed");
        assert_eq!(
            Volume::new(100).map(Volume::get),
            Some(100),
            "100 is allowed"
        );
        assert_eq!(Volume::new(101), None, "values above 100 are rejected");
    }
}
