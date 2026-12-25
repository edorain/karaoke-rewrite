use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};

use thiserror::Error;

use crate::{PlayToken, Playback, PlaybackFailure, SongId, Volume};

mod transition;
pub use transition::{
    apply, apply_player_event, discard_download, install_download, register_singer, replace_catalog,
};

/// A server-assigned singer identity within the current session.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct ClientId(u64);

impl ClientId {
    /// Wraps a singer ID allocated by the server.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric identity.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A monotonic identifier for one intentionally queued request.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EntryId(u64);

impl EntryId {
    /// Wraps an allocated entry ID or an ID supplied as a command target.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric identity.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The number of committed state changes since the session started.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Revision(u64);

impl Revision {
    /// Returns the numeric revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    const fn next(self) -> Result<Self, Rejection> {
        match self.0.checked_add(1) {
            Some(revision) => Ok(Self(revision)),
            None => Err(Rejection::RevisionExhausted),
        }
    }
}

/// Text supplied by the server boundary for display as a singer's name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisplayName(String);

impl DisplayName {
    /// Wraps a name after the caller has validated its input bounds.
    #[must_use]
    pub const fn new(value: String) -> Self {
        Self(value)
    }

    /// Returns the name as shown to singers.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Authority granted to the connection by the server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    /// The connection may edit all pending entries.
    Host,
    /// The connection may add requests and remove its own pending entries.
    Guest,
}

/// Trusted inputs supplied by the server for one command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ctx {
    /// The authenticated singer.
    pub client: ClientId,
    /// The authority of this connection.
    pub role: Role,
    /// Fresh allocated entry ID when applying an add command.
    pub entry_id: Option<EntryId>,
}

/// A session request, attributed to one authenticated singer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueueEntry {
    /// The stable identity of this request.
    pub id: EntryId,
    /// The requested song.
    pub song: SongId,
    /// The catalog title at the time this request was queued.
    pub title: String,
    /// The singer whose current display name is shown for the request.
    pub singer: ClientId,
}

/// A queued request awaiting its turn or its downloaded media.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingEntry {
    /// The stable identity of this request.
    pub id: EntryId,
    /// The catalog song, available once the media is ready.
    pub song: Option<SongId>,
    /// The display title, provisional until downloaded media is installed.
    pub title: String,
    /// The singer whose current display name is shown for the request.
    pub singer: ClientId,
}

/// The current request and the generation of its player load.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CurrentEntry {
    /// The request selected for playback.
    pub entry: QueueEntry,
    /// The generation that belongs to this load.
    pub play_token: PlayToken,
}

/// One of the bundled profile pictures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Picture(u8);

impl Picture {
    /// Accepts only the four bundled pictures.
    #[must_use]
    pub const fn new(id: u8) -> Option<Self> {
        if id >= 1 && id <= 4 {
            Some(Self(id))
        } else {
            None
        }
    }

    /// Returns the stable preset ID.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// A singer intent for the queue, playback, or their own profile.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    /// Adds an intentional request for the authenticated singer.
    AddToQueue(SongId),
    /// Queues an admitted download under a provisional title.
    QueueDownload(String),
    /// Removes a pending request owned by the authenticated singer.
    RemoveOwnEntry(EntryId),
    /// Removes any pending request with host authority.
    RemoveAnyEntry(EntryId),
    /// Moves one pending request after another or to the front.
    Reorder {
        /// The request to move.
        entry: EntryId,
        /// The pending anchor, or `None` to move to the front.
        after: Option<EntryId>,
    },
    /// Clears the pending queue with host authority.
    ClearQueue,
    /// Changes the authenticated singer's display name.
    RenameSelf(DisplayName),
    /// Changes the authenticated singer’s profile picture.
    SelectPicture(Option<Picture>),
    /// Requests a catalog rescan with host authority.
    RescanLibrary,
    /// Advances past the current song.
    Skip,
    /// Brings back the song that the last skip moved past, while its replacement is still current.
    UndoSkip,
    /// Reloads the current request from the start.
    Restart,
    /// Pauses playing media.
    Pause,
    /// Resumes paused media.
    Resume,
    /// Requests audio selection for a loaded generation.
    SelectAudio(PlayToken),
    /// Requests a seek within a loaded generation.
    Seek(PlayToken),
    /// Requests a shared playback tuning adjustment for a loaded generation.
    Tune(PlayToken, crate::PitchTempoChange),
    /// Find or install synchronized lyrics for the active song.
    RetrieveLyrics(PlayToken),
    /// Requests a host-only change of the session loudness leveling preference.
    SetNormalization,
    /// Shows or hides the join QR during the current playback session.
    SetJoinQr(bool),
    /// Sets the shared volume to a validated percentage.
    SetVolume(Volume),
}

/// An observable change within one accepted revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    /// An intentional request was added to the queue.
    EntryAdded(PendingEntry),
    /// A pending download became playable in its existing position.
    EntryReady(QueueEntry),
    /// The first playable entry was selected and a player load was requested.
    PlaybackLoading(CurrentEntry),
    /// The loaded player generation is ready and playback should start.
    PlaybackStarted(PlayToken),
    /// The playing generation should be paused.
    PlaybackPaused(PlayToken),
    /// The paused generation should resume playback.
    PlaybackResumed(PlayToken),
    /// Playback no longer has a current request.
    PlaybackIdle,
    /// The media position of the current generation changed.
    PlaybackPosition {
        /// Generation that reported the position.
        token: PlayToken,
        /// Last accepted elapsed media time.
        elapsed: Duration,
    },
    /// The shared volume setting changed.
    VolumeChanged(Volume),
    /// The shared join QR overlay preference changed.
    JoinQrChanged(bool),
    /// The current generation failed before playback advanced.
    PlaybackFailed {
        /// Generation that failed.
        token: PlayToken,
        /// Category of the reported failure.
        reason: PlaybackFailure,
    },
    /// A pending request was removed.
    EntryRemoved(EntryId),
    /// A pending request was moved to a new position.
    EntryReordered {
        /// The moved request.
        entry: EntryId,
        /// The pending anchor, or `None` for the front.
        after: Option<EntryId>,
    },
    /// All pending requests were removed.
    PendingCleared,
    /// A successful scan replaced the catalog.
    CatalogReplaced,
    /// A new singer was registered for this session.
    SingerJoined {
        /// New public singer identity.
        singer: ClientId,
        /// The initial display name assigned by the server.
        name: DisplayName,
    },
    /// A singer's display name changed.
    SingerRenamed {
        /// The authenticated singer.
        singer: ClientId,
        /// Their new display name.
        name: DisplayName,
        /// Their current picture.
        picture: Option<Picture>,
    },
    /// A singer selected a profile picture.
    SingerPictureChanged {
        /// The authenticated singer.
        singer: ClientId,
        /// Their current display name.
        name: DisplayName,
        /// Their selected picture.
        picture: Option<Picture>,
    },
}

/// A command could not be accepted.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum Rejection {
    /// The connection's role or the request's ownership forbids the command.
    #[error("this action is forbidden")]
    Forbidden,
    /// The trusted sender is absent from this session.
    #[error("the singer is not registered in this session")]
    UnknownClient,
    /// The server tried to register an existing singer ID.
    #[error("the singer is already registered in this session")]
    ClientAlreadyRegistered,
    /// The requested song is absent from the current catalog.
    #[error("the song is not in the library catalog")]
    UnknownSong,
    /// A library edit would change the source of a current or pending request.
    #[error("a song involved in the library edit is in use")]
    SongInUse,
    /// The target or anchor is absent from the pending queue.
    #[error("the entry is not in the pending queue")]
    EntryNotPending,
    /// Reordering named the moving entry as its own anchor.
    #[error("the entry cannot be its own reorder anchor")]
    SelfAnchor,
    /// The server did not supply a fresh monotonic entry ID.
    #[error("the new request needs a fresh entry ID")]
    InvalidEntryId,
    /// The requested transport control is invalid in the current phase.
    #[error("the playback control is not available in the current state")]
    InvalidPlaybackState,
    /// The command targets a player load that is no longer current.
    #[error("the playback generation changed")]
    StalePlayback,
    /// No revision can be allocated for a state change.
    #[error("the session has run out of revisions")]
    RevisionExhausted,
}

/// Authoritative state for the current karaoke session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct State {
    revision: Revision,
    catalog: Arc<BTreeMap<SongId, String>>,
    catalog_revision: Option<Revision>,
    names: BTreeMap<ClientId, DisplayName>,
    pictures: BTreeMap<ClientId, Picture>,
    last_entry_id: Option<EntryId>,
    playback: Playback,
    volume: Option<Volume>,
    join_qr: bool,
    pending: Vec<PendingEntry>,
    skipped: Option<Skipped>,
}

/// The song that the last skip moved past, kept so that the skip can be undone once.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Skipped {
    entry: QueueEntry,
    position: Duration,
    replacement: Option<PlayToken>,
}

impl State {
    /// Starts an empty queue with caller-supplied catalog and singer names.
    #[must_use]
    pub fn new(catalog: BTreeSet<SongId>, names: BTreeMap<ClientId, DisplayName>) -> Self {
        let catalog = catalog
            .into_iter()
            .map(|id| {
                let title = id.as_str().to_owned();
                (id, title)
            })
            .collect();
        Self {
            revision: Revision::default(),
            catalog: Arc::new(catalog),
            catalog_revision: None,
            names,
            pictures: BTreeMap::new(),
            last_entry_id: None,
            playback: Playback::Idle,
            volume: None,
            join_qr: false,
            pending: Vec::new(),
            skipped: None,
        }
    }

    /// Starts a session with a configured player volume.
    #[must_use]
    pub fn new_with_volume(
        catalog: BTreeSet<SongId>,
        names: BTreeMap<ClientId, DisplayName>,
        volume: Volume,
    ) -> Self {
        Self {
            volume: Some(volume),
            ..Self::new(catalog, names)
        }
    }

    /// Returns the committed revision of the session.
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }

    /// Whether the join QR should be shown over active playback.
    #[must_use]
    pub const fn join_qr(&self) -> bool {
        self.join_qr
    }

    /// Returns the revision of the last successful catalog replacement.
    #[must_use]
    pub const fn catalog_revision(&self) -> Option<Revision> {
        self.catalog_revision
    }

    /// Returns whether a song belongs to the currently published catalog.
    #[must_use]
    pub fn has_song(&self, song: &SongId) -> bool {
        self.catalog.contains_key(song)
    }

    /// Checks whether the host may rename a catalogued song to the given ID.
    ///
    /// # Errors
    ///
    /// Rejects a guest, an unknown source, or either path being current or pending.
    pub fn check_song_rename(
        &self,
        role: Role,
        source: &SongId,
        destination: &SongId,
    ) -> Result<(), Rejection> {
        self.check_library_edit(role, source, Some(destination))
    }

    /// Checks whether the host may delete a catalogued song.
    ///
    /// # Errors
    ///
    /// Rejects a guest, an unknown song, or a song that is current or pending.
    pub fn check_song_delete(&self, role: Role, song: &SongId) -> Result<(), Rejection> {
        self.check_library_edit(role, song, None)
    }

    fn check_library_edit(
        &self,
        role: Role,
        source: &SongId,
        destination: Option<&SongId>,
    ) -> Result<(), Rejection> {
        if role != Role::Host {
            return Err(Rejection::Forbidden);
        }
        if !self.catalog.contains_key(source) {
            return Err(Rejection::UnknownSong);
        }
        if self
            .current()
            .map(|current| &current.entry.song)
            .into_iter()
            .chain(self.pending.iter().filter_map(|entry| entry.song.as_ref()))
            .any(|song| song == source || Some(song) == destination)
        {
            return Err(Rejection::SongInUse);
        }
        Ok(())
    }

    /// Where an undone skip would resume, while the last skip can still be undone.
    #[must_use]
    pub fn undo_skip_position(&self) -> Option<Duration> {
        self.skipped
            .as_ref()
            .filter(|skipped| {
                skipped.replacement == self.current().map(|current| current.play_token)
            })
            .map(|skipped| skipped.position)
    }

    /// Returns the request selected for playback, if any.
    #[must_use]
    pub const fn current(&self) -> Option<&CurrentEntry> {
        self.playback.current()
    }

    /// Returns the shared playback phase.
    #[must_use]
    pub const fn playback(&self) -> &Playback {
        &self.playback
    }

    /// Returns the shared volume override if one has been set.
    #[must_use]
    pub const fn volume(&self) -> Option<Volume> {
        self.volume
    }

    /// Returns pending requests in playback order.
    #[must_use]
    pub const fn pending(&self) -> &[PendingEntry] {
        self.pending.as_slice()
    }

    /// Resolves the singer's current name for past and future requests.
    #[must_use]
    pub fn display_name(&self, singer: ClientId) -> Option<&DisplayName> {
        self.names.get(&singer)
    }

    /// Returns a singer’s selected picture, if any.
    #[must_use]
    pub fn picture(&self, singer: ClientId) -> Option<Picture> {
        self.pictures.get(&singer).copied()
    }

    /// Returns singer identities and their display names in identity order.
    pub fn singers(&self) -> impl Iterator<Item = (ClientId, &DisplayName)> {
        self.names.iter().map(|(&id, name)| (id, name))
    }
}

/// The outcome of an accepted command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Applied {
    /// The resulting state, with one revision increment for a change.
    pub state: State,
    /// Ordered public events for the new revision, empty for no-ops.
    pub events: Vec<Event>,
}
