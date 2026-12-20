use std::time::Duration;

use karaoke_core::{Event, PendingEntry, Playback, PlaybackFailure, QueueEntry, State, Volume};
use serde::{Deserialize, Serialize};

/// A public singer identity and display name.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SingerView {
    /// Singer ID in this session.
    pub client_id: u64,
    /// Current display name.
    pub name: String,
    /// Selected preset, omitted for the default icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<u8>,
}

/// One request in the queue.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EntryView {
    /// Stable request ID.
    pub entry_id: u64,
    /// Song ID in the library, omitted until the download is installed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub song_id: String,
    /// Catalog title when the request was queued.
    pub title: String,
    /// Public ID of the requesting singer.
    pub singer_id: u64,
    /// Whether the entry is waiting for downloaded media.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub downloading: bool,
}

impl From<&QueueEntry> for EntryView {
    fn from(entry: &QueueEntry) -> Self {
        Self {
            entry_id: entry.id.get(),
            song_id: entry.song.as_str().to_owned(),
            title: entry.title.clone(),
            singer_id: entry.singer.get(),
            downloading: false,
        }
    }
}

impl From<&PendingEntry> for EntryView {
    fn from(entry: &PendingEntry) -> Self {
        Self {
            entry_id: entry.id.get(),
            song_id: entry
                .song
                .as_ref()
                .map_or_else(String::new, |song| song.as_str().to_owned()),
            title: entry.title.clone(),
            singer_id: entry.singer.get(),
            downloading: entry.song.is_none(),
        }
    }
}

/// A playback phase visible to clients.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlaybackView {
    /// No current request.
    Idle,
    /// Preparing a request for playback.
    Loading {
        /// Request being loaded.
        entry: EntryView,
    },
    /// Playback is active.
    Playing {
        /// Request being played.
        entry: EntryView,
        /// Last accepted position in milliseconds.
        position_ms: u64,
    },
    /// Playback is paused.
    Paused {
        /// Request paused.
        entry: EntryView,
        /// Last accepted position in milliseconds.
        position_ms: u64,
    },
}

fn milliseconds(value: Duration) -> u64 {
    u64::try_from(value.as_millis()).unwrap_or(u64::MAX)
}

impl From<&Playback> for PlaybackView {
    fn from(playback: &Playback) -> Self {
        match playback {
            Playback::Idle => Self::Idle,
            Playback::Loading(current) => Self::Loading {
                entry: (&current.entry).into(),
            },
            Playback::Playing { current, position } => Self::Playing {
                entry: (&current.entry).into(),
                position_ms: milliseconds(*position),
            },
            Playback::Paused { current, position } => Self::Paused {
                entry: (&current.entry).into(),
                position_ms: milliseconds(*position),
            },
        }
    }
}

/// Public state at a snapshot boundary. Bearer tokens and engine identifiers stay server-side.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublicState {
    /// Current playback phase.
    pub playback: PlaybackView,
    /// Shared volume override, if assigned.
    pub volume: Option<u8>,
    /// Pending songs in playback order.
    pub pending: Vec<EntryView>,
    /// Singer identities that entries can reference.
    pub singers: Vec<SingerView>,
}

impl From<&State> for PublicState {
    fn from(state: &State) -> Self {
        Self {
            playback: state.playback().into(),
            volume: state.volume().map(Volume::get),
            pending: state.pending().iter().map(EntryView::from).collect(),
            singers: state
                .singers()
                .map(|(id, name)| SingerView {
                    client_id: id.get(),
                    name: name.as_str().to_owned(),
                    picture: state.picture(id).map(karaoke_core::Picture::get),
                })
                .collect(),
        }
    }
}

/// A public playback failure category.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WireFailure {
    /// The source could no longer be opened.
    SourceUnavailable,
    /// The playback engine exited.
    EngineExited,
    /// A playback operation failed.
    EngineOperation,
}

impl From<PlaybackFailure> for WireFailure {
    fn from(reason: PlaybackFailure) -> Self {
        match reason {
            PlaybackFailure::SourceUnavailable => Self::SourceUnavailable,
            PlaybackFailure::EngineExited => Self::EngineExited,
            PlaybackFailure::EngineOperation => Self::EngineOperation,
        }
    }
}

/// One public change in an ordered revision batch.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireEvent {
    /// A request entered the pending queue.
    EntryAdded {
        /// New request.
        entry: EntryView,
    },
    /// An existing pending entry now refers to playable library media.
    EntryReady {
        /// The request with its installed song and catalog title.
        entry: EntryView,
    },
    /// A request was promoted or reloaded.
    PlaybackLoading {
        /// Request selected for playback.
        entry: EntryView,
    },
    /// The loading request started at zero.
    PlaybackStarted,
    /// Playback paused at the last reported position.
    PlaybackPaused,
    /// Playback resumed from the last reported position.
    PlaybackResumed,
    /// The current request was cleared.
    PlaybackIdle,
    /// The current request's reported position changed.
    PlaybackPosition {
        /// Elapsed milliseconds within the request.
        position_ms: u64,
    },
    /// The volume override changed.
    VolumeChanged {
        /// Whole percentage.
        volume: u8,
    },
    /// Shared join QR overlay visibility changed.
    JoinQrChanged {
        /// Whether the overlay should be visible.
        visible: bool,
    },
    /// The previous playback operation failed.
    PlaybackFailed {
        /// Category of failure.
        reason: WireFailure,
    },
    /// A pending request was removed.
    EntryRemoved {
        /// Request ID.
        entry_id: u64,
    },
    /// A pending request moved in the queue.
    EntryReordered {
        /// Moved request ID.
        entry_id: u64,
        /// Pending anchor, or null for the front.
        after: Option<u64>,
    },
    /// Pending requests were cleared.
    PendingCleared,
    /// The media library published a replacement catalog.
    CatalogReplaced,
    /// A singer joined or changed their display name.
    SingerChanged {
        /// Identity and current display name.
        singer: SingerView,
    },
}

impl From<&Event> for WireEvent {
    fn from(event: &Event) -> Self {
        match event {
            Event::EntryAdded(entry) => Self::EntryAdded {
                entry: entry.into(),
            },
            Event::EntryReady(entry) => Self::EntryReady {
                entry: entry.into(),
            },
            Event::PlaybackLoading(current) => Self::PlaybackLoading {
                entry: (&current.entry).into(),
            },
            Event::PlaybackStarted(_) => Self::PlaybackStarted,
            Event::PlaybackPaused(_) => Self::PlaybackPaused,
            Event::PlaybackResumed(_) => Self::PlaybackResumed,
            Event::PlaybackIdle => Self::PlaybackIdle,
            Event::PlaybackPosition { elapsed, .. } => Self::PlaybackPosition {
                position_ms: milliseconds(*elapsed),
            },
            Event::VolumeChanged(volume) => Self::VolumeChanged {
                volume: volume.get(),
            },
            Event::JoinQrChanged(visible) => Self::JoinQrChanged { visible: *visible },
            Event::PlaybackFailed { reason, .. } => Self::PlaybackFailed {
                reason: (*reason).into(),
            },
            Event::EntryRemoved(entry) => Self::EntryRemoved {
                entry_id: entry.get(),
            },
            Event::EntryReordered { entry, after } => Self::EntryReordered {
                entry_id: entry.get(),
                after: after.map(karaoke_core::EntryId::get),
            },
            Event::PendingCleared => Self::PendingCleared,
            Event::CatalogReplaced => Self::CatalogReplaced,
            Event::SingerRenamed {
                singer,
                name,
                picture,
            }
            | Event::SingerPictureChanged {
                singer,
                name,
                picture,
            } => Self::SingerChanged {
                singer: SingerView {
                    client_id: singer.get(),
                    name: name.as_str().to_owned(),
                    picture: picture.map(karaoke_core::Picture::get),
                },
            },
            Event::SingerJoined { singer, name } => Self::SingerChanged {
                singer: SingerView {
                    client_id: singer.get(),
                    name: name.as_str().to_owned(),
                    picture: None,
                },
            },
        }
    }
}
