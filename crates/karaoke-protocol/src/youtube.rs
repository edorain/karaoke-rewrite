use serde::{Deserialize, Serialize};

/// Search terms submitted to the online video provider.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct YouTubeQuery {
    /// Song or artist text.
    pub q: String,
}

/// One downloadable video returned by the search endpoint.
#[derive(Debug, Serialize)]
pub struct YouTubeResult {
    /// Display title from the provider.
    pub title: String,
    /// Canonical watch URL accepted by the existing download intent.
    pub url: String,
}

/// Encodes online search results as JSON.
///
/// # Errors
///
/// Returns a serialization error if results cannot be encoded.
pub fn encode_youtube(results: &[YouTubeResult]) -> serde_json::Result<String> {
    serde_json::to_string(results)
}
