use karaoke_core::{Rejection, Role};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ProtocolVersion, PublicState, SessionToken, WireEvent};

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
    /// The server could not complete the operation.
    Internal,
}

impl From<Rejection> for WireRejection {
    fn from(reason: Rejection) -> Self {
        match reason {
            Rejection::Forbidden => Self::Forbidden,
            Rejection::UnknownSong => Self::UnknownSong,
            Rejection::EntryNotPending => Self::EntryNotPending,
            Rejection::SelfAnchor => Self::SelfAnchor,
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

/// A versioned server-to-client application message.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServerMessage {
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
