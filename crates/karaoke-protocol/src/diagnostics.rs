use serde::Serialize;

use crate::{PublicState, WireRejection};

/// The host-only debug response.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Diagnostics {
    /// Current revision of the public snapshot.
    pub revision: u64,
    /// Current public session state.
    pub state: PublicState,
    /// Recent command outcomes, oldest first.
    pub recent: Vec<DiagnosticRecord>,
}

/// A command's correlation fields without private request contents.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct DiagnosticRecord {
    /// The authenticated singer.
    pub client_id: u64,
    /// The connection that sent the intent.
    pub connection_id: u64,
    /// The client's command ID.
    pub command_id: u64,
    /// The current revision at evaluation time.
    pub revision: u64,
    /// The command's outcome.
    pub outcome: DiagnosticOutcome,
}

/// Result of evaluating a command.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DiagnosticOutcome {
    /// The request was accepted.
    Accepted {
        /// The revision returned in the receipt.
        revision: u64,
    },
    /// The request was rejected.
    Rejected {
        /// Public rejection reason.
        reason: WireRejection,
    },
}

/// Encodes the host's diagnostic state.
///
/// # Errors
///
/// Returns a serialization error if JSON encoding fails.
pub fn encode_diagnostics(diagnostics: &Diagnostics) -> serde_json::Result<String> {
    serde_json::to_string(diagnostics)
}
