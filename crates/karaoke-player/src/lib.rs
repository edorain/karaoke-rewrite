//! Playback engine boundary for the home karaoke system.

use std::{collections::BTreeSet, io, path::Path, time::Duration};

use karaoke_core::{PlayToken, Volume};

mod mpv;
pub use mpv::{MpvOptions, MpvOutput, MpvPlayer, SubtitleTrack};

/// The optional controls available in an engine.
pub type PlayerCaps = BTreeSet<PlayerCapability>;

/// An optional engine control beyond the base player operations.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PlayerCapability {
    /// Independent pitch adjustment.
    Pitch,
    /// Independent tempo adjustment.
    Tempo,
    /// Audio delay adjustment.
    AudioDelay,
    /// Subtitle controls.
    Subtitles,
}

/// An observation tied to a specific player load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerEvent {
    /// The source is ready to play.
    Loaded(PlayToken),
    /// The source reached its end.
    Ended(PlayToken),
    /// The host requested a skip from the focused playback window.
    SkipRequested(PlayToken),
    /// The source's duration is known.
    Duration {
        /// Generation of the loaded source.
        token: PlayToken,
        /// Duration of the source.
        length: Duration,
    },
    /// The source's playback position changed.
    Position {
        /// Generation of the loaded source.
        token: PlayToken,
        /// Elapsed media time within the source.
        elapsed: Duration,
    },
    /// The source or engine reported an error.
    Error {
        /// Generation affected by the error.
        token: PlayToken,
        /// Class of failure reported by the source or engine.
        kind: io::ErrorKind,
    },
}

/// Commands issued by the player worker to its playback engine.
pub trait Player {
    /// Reports supported optional controls.
    fn capabilities(&self) -> PlayerCaps;

    /// Requests a load for a path already checked by the caller.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the request cannot be issued.
    fn load(&mut self, source: &Path, token: PlayToken) -> io::Result<()>;

    /// Starts a source after it reports that it is loaded.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the engine cannot start playback.
    fn play(&mut self) -> io::Result<()>;

    /// Pauses active playback.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the engine cannot pause playback.
    fn pause(&mut self) -> io::Result<()>;

    /// Resumes paused playback.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the engine cannot resume playback.
    fn resume(&mut self) -> io::Result<()>;

    /// Moves the position within the current source.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the seek operation fails.
    fn seek(&mut self, elapsed: Duration) -> io::Result<()>;

    /// Sets the engine volume to a validated percentage.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the engine cannot set its volume.
    fn set_volume(&mut self, volume: Volume) -> io::Result<()>;

    /// Stops the current source.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the engine cannot stop playback.
    fn stop(&mut self) -> io::Result<()>;
}
