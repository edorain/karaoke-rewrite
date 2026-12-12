use std::time::Duration;

use crate::{CurrentEntry, PlayToken};

/// The shared player phase and the request selected for playback.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Playback {
    /// No request is selected.
    #[default]
    Idle,
    /// A source was selected and the engine has yet to confirm the load.
    Loading(CurrentEntry),
    /// The selected source is playing.
    Playing {
        /// The request and generation currently playing.
        current: CurrentEntry,
        /// The last accepted elapsed media time.
        position: Duration,
    },
    /// The selected source is paused.
    Paused {
        /// The request and generation currently paused.
        current: CurrentEntry,
        /// The last accepted elapsed media time.
        position: Duration,
    },
}

impl Playback {
    /// Returns the selected request and generation during an active phase.
    #[must_use]
    pub const fn current(&self) -> Option<&CurrentEntry> {
        match self {
            Self::Idle => None,
            Self::Loading(current)
            | Self::Playing { current, .. }
            | Self::Paused { current, .. } => Some(current),
        }
    }

    /// Returns the last accepted media position during playing or paused playback.
    #[must_use]
    pub const fn position(&self) -> Option<Duration> {
        match self {
            Self::Idle | Self::Loading(_) => None,
            Self::Playing { position, .. } | Self::Paused { position, .. } => Some(*position),
        }
    }
}

/// The kind of playback failure the player worker reported.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaybackFailure {
    /// The source could no longer be opened.
    SourceUnavailable,
    /// The engine exited unexpectedly.
    EngineExited,
    /// An engine operation such as loading, decoding, or playing failed.
    EngineOperation,
}

/// A trusted player observation from the worker for one load generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaybackObservation {
    /// The current source is ready to play.
    Loaded(PlayToken),
    /// Playback reached the end of this source.
    Ended(PlayToken),
    /// The source or engine failed.
    Error {
        /// The player load affected by the error.
        token: PlayToken,
        /// The category of failure exposed to the session.
        reason: PlaybackFailure,
    },
    /// Playback reported a media position.
    Position {
        /// The player load reporting its position.
        token: PlayToken,
        /// Elapsed media time within the current source.
        elapsed: Duration,
    },
}

impl PlaybackObservation {
    pub(crate) const fn token(self) -> PlayToken {
        match self {
            Self::Loaded(token)
            | Self::Ended(token)
            | Self::Error { token, .. }
            | Self::Position { token, .. } => token,
        }
    }
}
