//! Versioned WebSocket messages for the home karaoke system.

mod client;
mod diagnostics;
mod library;
mod normalization;
pub use normalization::{WireNormalizationParameter, WireNormalizationSettings};
mod server;
pub use server::{WireLoop, WireSubtitleTrack};
mod token;
mod view;
mod youtube;

#[cfg(test)]
mod download_options_tests;
#[cfg(test)]
mod download_queue_tests;
#[cfg(test)]
mod download_tests;
#[cfg(test)]
mod instrumental_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tuning_tests;
#[cfg(test)]
mod video_timing_tests;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use client::{
    ClientMessage, DecodeError, Intent, WireDownloadQuality, decode_client, encode_client,
};
pub use diagnostics::{DiagnosticOutcome, DiagnosticRecord, Diagnostics, encode_diagnostics};
pub use library::{
    LibraryPage, LibraryQuery, LibrarySong, LibrarySort, LibraryStatus, LibraryWarning,
    LibraryWarningReason, encode_library,
};
pub use server::{
    ErrorCode, ServerMessage, WireAudioMode, WireDownloadCopy, WireDownloadJob, WireDownloadStatus,
    WireInstrumentalStatus, WireLoudness, WireRejection, WireRole, decode_server, encode_server,
};
pub use token::{InvalidToken, SessionToken};
pub use view::{EntryView, PlaybackView, PublicState, SingerView, WireEvent, WireFailure};

pub use youtube::{YouTubeQuery, YouTubeResult, encode_youtube};

/// Maximum size of an inbound WebSocket message in bytes.
pub const MAX_INBOUND_BYTES: usize = 64 * 1024;

/// The protocol version supported by this workspace.
pub const VERSION: ProtocolVersion = ProtocolVersion;

/// The version-1 marker, serialized as the JSON number 1.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct ProtocolVersion;

/// An unsupported protocol version.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
#[error("unsupported protocol version")]
pub struct UnsupportedVersion;

impl TryFrom<u8> for ProtocolVersion {
    type Error = UnsupportedVersion;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if value == 1 {
            Ok(Self)
        } else {
            Err(UnsupportedVersion)
        }
    }
}

impl From<ProtocolVersion> for u8 {
    fn from(_: ProtocolVersion) -> Self {
        1
    }
}

mod lyrics;
#[cfg(test)]
mod lyrics_tests;
#[cfg(test)]
mod subtitle_tests;
pub use lyrics::{LyricCandidate, LyricStatus, RetrievedLyrics, decode_lyric_candidates};
