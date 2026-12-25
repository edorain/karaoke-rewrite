use std::collections::BTreeMap;

use karaoke_core::{Rejection, Role};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ProtocolVersion, PublicState, SessionToken, WireDownloadQuality, WireEvent};

/// Authority assigned to this connection by the server.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireRole {
    /// Local host authority.
    Host,
    /// Guest authority.
    Guest,
}

impl From<WireRole> for Role {
    fn from(role: WireRole) -> Self {
        match role {
            WireRole::Host => Self::Host,
            WireRole::Guest => Self::Guest,
        }
    }
}

/// A public command rejection reason.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Error, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[error("{self:?}")]
pub enum WireRejection {
    /// This connection lacks the required authority.
    Forbidden,
    /// The request depends on a different revision.
    Stale,
    /// The same ID was used for different content.
    Conflict,
    /// The actor mailbox or the connection's command budget is full.
    Busy,
    /// Command arguments or shape were invalid.
    InvalidCommand,
    /// The song is absent from the current catalog.
    UnknownSong,
    /// The target or anchor is absent from pending requests.
    EntryNotPending,
    /// The move anchors the moving request to itself.
    SelfAnchor,
    /// The playback phase does not support this command.
    InvalidPlaybackState,
    /// A local library scan cannot be scheduled.
    LibraryUnavailable,
    /// A song involved in a library edit is playing or queued.
    SongInUse,
    /// A file already uses the target name, or a subtitle belongs to multiple songs.
    LibraryNameConflict,
    /// The library file could not be renamed.
    LibraryRenameFailed,
    /// The library worker could not delete the song.
    LibraryDeleteFailed,
    /// The download adapter is unavailable.
    DownloadUnavailable,
    /// The requested audio or its playback worker is unavailable.
    AudioUnavailable,
    /// This client already has a different outstanding download request.
    DownloadClientBusy,
    /// All distinct download slots are occupied.
    DownloadQueueFull,
    /// The download job does not exist or has already ended.
    DownloadNotActive,
    /// The server could not complete the operation.
    Internal,
}

impl From<Rejection> for WireRejection {
    fn from(reason: Rejection) -> Self {
        match reason {
            Rejection::Forbidden => Self::Forbidden,
            Rejection::UnknownSong => Self::UnknownSong,
            Rejection::SongInUse => Self::SongInUse,
            Rejection::EntryNotPending => Self::EntryNotPending,
            Rejection::SelfAnchor => Self::SelfAnchor,
            Rejection::StalePlayback => Self::Stale,
            Rejection::InvalidPlaybackState => Self::InvalidPlaybackState,
            Rejection::UnknownClient
            | Rejection::ClientAlreadyRegistered
            | Rejection::InvalidEntryId
            | Rejection::RevisionExhausted => Self::Internal,
        }
    }
}

/// A connection-level error that has no command receipt.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// A supplied token was not issued by this server session.
    InvalidSession,
    /// The connection did not deliver a valid application frame.
    InvalidMessage,
    /// The server could not establish the session.
    Unavailable,
}

/// Private download progress independent of the public playback revision.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireDownloadStatus {
    /// Waiting for the download worker.
    Pending,
    /// Download or installation is in progress.
    Running,
    /// The track is available in the catalog.
    Succeeded,
    /// The download failed.
    Failed,
    /// The host cancelled the job.
    Cancelled,
    /// The worker reached its deadline.
    TimedOut,
}

/// One active download visible to the local host.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireDownloadJob {
    /// Shared job ID.
    pub job_id: u64,
    /// `YouTube` video ID.
    pub video_id: String,
}

/// An active download and the settings identifying its copy.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireDownloadCopy {
    /// Shared job ID.
    pub job_id: u64,
    /// `YouTube` video ID.
    pub video_id: String,
    /// Requested quality ceiling.
    pub quality: WireDownloadQuality,
    /// Whether the job will include available creator captions.
    pub captions: bool,
}

/// Audio heard by everyone for one player load.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireAudioMode {
    /// The original media audio.
    #[default]
    Original,
    /// The prepared accompaniment.
    Instrumental,
}

/// Shared instrumental preparation status for a library song.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireInstrumentalStatus {
    /// The separator is processing this song.
    Preparing,
    /// The worker published the instrumental.
    Ready,
    /// The worker could not prepare the song.
    Failed,
}

/// Host-visible analysis status for one audio variant.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireLoudness {
    /// Measurement is in progress.
    Analyzing,
    /// Measurement was unsuccessful.
    Failed,
    /// Whole-track measurements are available.
    Ready {
        /// Integrated loudness in tenths of a LUFS.
        integrated_tenths: i32,
        /// True peak in tenths of a dBTP, absent for silence.
        peak_tenths: Option<i32>,
        /// Loudness range in tenths of a LU.
        range_tenths: i32,
    },
}

/// A versioned server-to-client application message.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServerMessage {
    /// Private synchronized-lyric lookup result.
    Lyrics {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Active playback generation.
        play_token: u64,
        /// Current lookup or installation outcome.
        status: crate::LyricStatus,
        /// Current media duration when known.
        duration_ms: Option<u64>,
        /// Available recording candidates.
        candidates: Vec<crate::LyricCandidate>,
    },
    /// Private confirmation of connection identity and authority.
    Welcome {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The authenticated client's public ID.
        client_id: u64,
        /// Authority of this connection.
        role: WireRole,
        /// Present only for a newly issued identity.
        token: Option<SessionToken>,
    },
    /// Complete public state at one revision.
    Snapshot {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Snapshot revision.
        revision: u64,
        /// Public session state.
        state: PublicState,
    },
    /// The ordered public changes for one revision.
    Event {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Resulting revision.
        revision: u64,
        /// Changes to apply as a batch.
        events: Vec<WireEvent>,
    },
    /// Private successful command receipt.
    Accepted {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The client's submitted command ID.
        command_id: u64,
        /// Resulting revision, or current revision for a no-op.
        revision: u64,
    },
    /// Private unsuccessful command receipt.
    Rejected {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The client's submitted command ID.
        command_id: u64,
        /// Public rejection reason.
        reason: WireRejection,
    },
    /// Advertises that the download worker is enabled.
    DownloadsAvailable {
        /// Protocol version.
        protocol_version: ProtocolVersion,
    },
    /// Active jobs visible to the local host for cancellation.
    DownloadQueue {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Active jobs in admission order.
        jobs: Vec<WireDownloadJob>,
    },
    /// Active jobs with copy settings, visible to the local host for cancellation.
    DownloadQueueWithOptions {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Active jobs in admission order.
        jobs: Vec<WireDownloadCopy>,
    },
    /// Private state of the recipient's latest download request.
    DownloadStatus {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Shared job ID.
        job_id: u64,
        /// State of the job.
        status: WireDownloadStatus,
    },
    /// Private copy settings accompanying a terminal download issue.
    DownloadDetails {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The affected copy, including the settings for retry.
        copy: WireDownloadCopy,
    },
    /// Shared preparation snapshot. Presence also advertises the separator.
    Instrumentals {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Song statuses that differ from Waiting.
        songs: BTreeMap<String, WireInstrumentalStatus>,
    },
    /// A preparation update independent of the playback revision.
    InstrumentalChanged {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Exact relative song ID.
        song_id: String,
        /// Latest preparation status.
        status: WireInstrumentalStatus,
    },
    /// Confirmed audio selection for the current player generation.
    AudioSelection {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The load that owns this selection.
        play_token: u64,
        /// Audio confirmed by the player.
        mode: WireAudioMode,
        /// Shared preference for later loads. Instrumental here while `mode` is Original means
        /// the session switches once the current song's instrumental is ready.
        preference: WireAudioMode,
        /// The player is processing an audio request.
        switching: bool,
    },
    /// Private notice that the player could not switch audio.
    AudioSwitchFailed {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The load for which selection failed.
        play_token: u64,
    },
    /// Confirmed subtitle choices for the current song.
    Subtitles {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Current play generation.
        play_token: u64,
        /// Available subtitle tracks.
        tracks: Vec<WireSubtitleTrack>,
        /// Confirmed track ID, zero for Off.
        selected: u32,
        /// A selection is awaiting confirmation.
        changing: bool,
    },
    /// Confirmed shared pitch, tempo and video timing for one load.
    PitchTempo {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The generation owning these settings.
        play_token: u64,
        /// Confirmed pitch shift in whole semitones.
        semitones: i8,
        /// Confirmed tempo percentage.
        tempo_percent: u8,
        /// Confirmed video offset in milliseconds.
        video_offset_ms: i16,
        /// A change is awaiting player confirmation.
        changing: bool,
    },
    /// Confirmed shared practice loop of one load, or none.
    PracticeLoop {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The generation owning the loop.
        play_token: u64,
        /// Confirmed loop, or null when no loop is active.
        range: Option<WireLoop>,
        /// A change is awaiting player confirmation.
        changing: bool,
    },
    /// Confirmed offset of the selected subtitle track.
    LyricTiming {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Current playback generation.
        play_token: u64,
        /// Confirmed selected subtitle track.
        track_id: u32,
        /// Signed lyric delay in milliseconds.
        offset_ms: i16,
    },
    /// Private notice that a playback tuning request failed.
    PitchTempoFailed {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The affected player generation.
        play_token: u64,
    },
    /// Host-only snapshot of the analyzed library variants.
    LoudnessCatalog {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Original audio measurements by song ID.
        original: BTreeMap<String, WireLoudness>,
        /// Instrumental audio measurements by song ID.
        instrumental: BTreeMap<String, WireLoudness>,
    },
    /// Host-only update for one library audio variant.
    LoudnessChanged {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Song ID.
        song_id: String,
        /// Measured audio variant.
        mode: WireAudioMode,
        /// Measurement status.
        analysis: WireLoudness,
    },
    /// Shared join QR availability and current playback preference.
    JoinQr {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Whether the overlay should be visible.
        visible: bool,
    },
    /// Host-only session leveling preference and confirmed application state.
    Normalization {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Whether leveling is enabled for the session.
        enabled: bool,
        /// Current generation, absent when idle.
        play_token: Option<u64>,
        /// Whether the player confirmed the envelope is active.
        active: bool,
    },
    /// Host-only advanced leveling settings.
    NormalizationSettings {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Current validated parameters.
        #[serde(with = "crate::normalization::WireNormalizationSettings")]
        settings: karaoke_core::NormalizationSettings,
    },
    /// Current seek range, sent to host connections.
    SeekRange {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Generation for the displayed range.
        play_token: u64,
        /// Duration in milliseconds.
        duration_ms: u64,
    },
    /// Private notice that the engine refused a seek.
    SeekFailed {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Generation affected by the failed seek.
        play_token: u64,
    },
    /// Loudness outline of one audio variant of the current load, for the
    /// seek track.
    Waveform {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// The load this outline belongs to.
        play_token: u64,
        /// The audio variant it was measured from.
        mode: WireAudioMode,
        /// Evenly spaced points from 0 to 100 across the whole track.
        peaks: Vec<u8>,
    },
    /// Reply to an application ping.
    Pong {
        /// Protocol version.
        protocol_version: ProtocolVersion,
    },
    /// Private connection-level error.
    Error {
        /// Protocol version.
        protocol_version: ProtocolVersion,
        /// Reason the connection cannot continue.
        code: ErrorCode,
    },
}

/// Encodes a server application frame.
///
/// # Errors
///
/// Returns a serialization error if JSON encoding fails.
pub fn encode_server(message: &ServerMessage) -> serde_json::Result<String> {
    serde_json::to_string(message)
}

/// Decodes a server application frame.
///
/// # Errors
///
/// Returns a JSON error for malformed, unsupported, or unknown fields.
pub fn decode_server(text: &str) -> serde_json::Result<ServerMessage> {
    serde_json::from_str(text)
}

#[cfg(test)]
mod normalization_tests {
    use super::*;
    use crate::{ClientMessage, Intent, VERSION, decode_client, encode_client};

    #[test]
    fn normalization_is_a_strict_host_intent_with_host_status_frames() {
        let json = r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"set_normalization","enabled":false}}"#;
        let frame = decode_client(json).unwrap();
        assert!(
            matches!(&frame, ClientMessage::Command { command: intent @ Intent::SetNormalization { enabled: false }, .. } if intent.requires_host())
        );
        insta::assert_snapshot!(encode_client(&frame).unwrap(), @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"set_normalization","enabled":false}}"#);
        assert!(
            decode_client(
                &json.replace("\"enabled\":false", "\"enabled\":false,\"role\":\"host\"")
            )
            .is_err()
        );
        let state = ServerMessage::Normalization {
            protocol_version: VERSION,
            enabled: true,
            play_token: Some(1_u64),
            active: false,
        };
        insta::assert_snapshot!(encode_server(&state).unwrap(), @r#"{"type":"normalization","protocol_version":1,"enabled":true,"play_token":1,"active":false}"#);
        let update = ServerMessage::LoudnessChanged {
            protocol_version: VERSION,
            song_id: "song.mp4".into(),
            mode: WireAudioMode::Instrumental,
            analysis: WireLoudness::Ready {
                integrated_tenths: -180_i32,
                peak_tenths: Some(-20_i32),
                range_tenths: 30_i32,
            },
        };
        insta::assert_snapshot!(encode_server(&update).unwrap(), @r#"{"type":"loudness_changed","protocol_version":1,"song_id":"song.mp4","mode":"instrumental","analysis":{"status":"ready","integrated_tenths":-180,"peak_tenths":-20,"range_tenths":30}}"#);
        let snapshot = ServerMessage::LoudnessCatalog {
            protocol_version: VERSION,
            original: BTreeMap::from([("song.mp4".into(), WireLoudness::Analyzing)]),
            instrumental: BTreeMap::new(),
        };
        insta::assert_snapshot!(encode_server(&snapshot).unwrap(), @r#"{"type":"loudness_catalog","protocol_version":1,"original":{"song.mp4":{"status":"analyzing"}},"instrumental":{}}"#);
    }
}

/// A confirmed practice loop in milliseconds from the start of the load.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireLoop {
    /// Loop start.
    pub start_ms: u32,
    /// Loop end.
    pub end_ms: u32,
}

/// A subtitle track available on the current player load.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WireSubtitleTrack {
    /// Engine track identifier.
    pub id: u32,
    /// Human-readable track label.
    pub label: String,
}
