//! Source identity and initial playback tuning settings.

use std::{fs::Metadata, os::unix::fs::MetadataExt};

use karaoke_core::{PitchTempoChange, Semitones, Tempo, VideoOffset};
use karaoke_player::MpvPlayer;
/// Durable video timing storage for the library.
pub mod persistence;
/// Durable subtitle settings storage.
pub mod subtitles;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct SourceVersion {
    device: u64,
    inode: u64,
    length: u64,
    modified: i64,
    modified_ns: i64,
}

impl From<&Metadata> for SourceVersion {
    fn from(metadata: &Metadata) -> Self {
        // As with the instrumental cache, a host rename preserves this identity.
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            length: metadata.len(),
            modified: metadata.mtime(),
            modified_ns: metadata.mtime_nsec(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Settings {
    pub(crate) pitch: Semitones,
    pub(crate) tempo: Tempo,
    pub(crate) video_offset: VideoOffset,
}

impl Settings {
    pub(super) fn apply(self, player: &mut MpvPlayer) -> std::io::Result<()> {
        if self.pitch != Semitones::NEUTRAL {
            player.tune(PitchTempoChange::Pitch(self.pitch))?;
        }
        if self.tempo != Tempo::NORMAL {
            player.tune(PitchTempoChange::Tempo(self.tempo))?;
        }
        if self.video_offset != VideoOffset::NEUTRAL {
            player.tune(PitchTempoChange::VideoOffset(self.video_offset))?;
        }
        Ok(())
    }
}
