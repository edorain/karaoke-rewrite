use serde::{Deserialize, Serialize};

/// An HTTP request to browse or search the current catalog.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LibraryQuery {
    /// Optional substring to find in song titles.
    pub q: Option<String>,
    /// Start index for the current query.
    pub offset: Option<usize>,
    /// Exact library-relative parent folder. An empty string selects the root.
    pub folder: Option<String>,
    /// Title order before taking a page.
    #[serde(default)]
    pub sort: LibrarySort,
}

/// Supported ordering of library search results.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    /// Sort by normalized title from A to Z.
    #[default]
    TitleAsc,
    /// Sort by normalized title from Z to A.
    TitleDesc,
}

/// One page from the current catalog and the latest scan status.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LibraryPage {
    /// Session revision at which the current catalog was installed.
    pub catalog_revision: Option<u64>,
    /// Latest scan status.
    pub status: LibraryStatus,
    /// Songs matching this page of the query.
    pub songs: Vec<LibrarySong>,
    /// Offset to request next, or null at the end.
    pub next_offset: Option<usize>,
    /// Total warnings from the last successful scan.
    pub warning_count: usize,
    /// First warnings in stable path order from the last successful scan.
    pub warnings: Vec<LibraryWarning>,
    /// Parent folders of catalogued songs. An empty string represents the root.
    #[serde(default)]
    pub folders: Vec<String>,
}

/// State of the library worker's most recent scan.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryStatus {
    /// No filesystem root was configured.
    #[default]
    NotConfigured,
    /// The worker is preparing the first catalog.
    Starting,
    /// The current catalog is available.
    Ready,
    /// The last scan failed. Any previous catalog is still available.
    Failed,
}

/// A song available to queue.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LibrarySong {
    /// Exact relative song ID.
    pub song_id: String,
    /// Original title.
    pub title: String,
}

/// A path omitted by the scanner.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LibraryWarning {
    /// Relative display path. Invalid UTF-8 is replaced for display only.
    pub path: String,
    /// Why the path was skipped.
    pub reason: LibraryWarningReason,
}

/// Public reasons the worker can skip a path.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryWarningReason {
    /// The path could not be read.
    Unreadable,
    /// The path was not valid UTF-8.
    NonUtf8,
    /// The path was a symlink.
    Symlink,
}

/// Encodes a library page as JSON.
///
/// # Errors
///
/// Returns a serialization error if the page cannot be encoded.
pub fn encode_library(page: &LibraryPage) -> serde_json::Result<String> {
    serde_json::to_string(page)
}

#[cfg(test)]
mod tests {
    use crate::{ClientMessage, DecodeError, Intent, decode_client, encode_client};

    #[test]
    fn library_delete_is_a_strict_host_intent() {
        let json = r#"{"type":"command","protocol_version":1,"command_id":2,"expected_revision":7,"command":{"type":"delete_song","song_id":"Album/Old.MP4"}}"#;
        let frame = decode_client(json).expect("delete command");
        assert!(
            matches!(&frame, ClientMessage::Command { command: intent @ Intent::DeleteSong { .. }, .. } if intent.requires_host())
        );
        insta::assert_snapshot!(encode_client(&frame).expect("encode delete"), @r#"{"type":"command","protocol_version":1,"command_id":2,"expected_revision":7,"command":{"type":"delete_song","song_id":"Album/Old.MP4"}}"#);
        let extra = json.replace("\"song_id\":", "\"confirmed\":true,\"song_id\":");
        assert_eq!(
            decode_client(&extra),
            Err(DecodeError::Invalid {
                command_id: Some(2)
            })
        );
    }

    #[test]
    fn library_rename_is_a_strict_host_intent() {
        let json = r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"rename_song","song_id":"Album/Old.MP4","title":"新しい曲"}}"#;
        let frame = decode_client(json).expect("rename command");
        assert!(
            matches!(&frame, ClientMessage::Command { command: intent @ Intent::RenameSong { .. }, .. } if intent.requires_host())
        );
        insta::assert_snapshot!(encode_client(&frame).expect("encode rename"), @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"rename_song","song_id":"Album/Old.MP4","title":"新しい曲"}}"#);
        let extra = json.replace("\"title\":", "\"folder\":\"Other\",\"title\":");
        assert_eq!(
            decode_client(&extra),
            Err(DecodeError::Invalid {
                command_id: Some(1)
            })
        );
    }
}
