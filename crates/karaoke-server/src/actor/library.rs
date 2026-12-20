use std::{collections::BTreeSet, io};

use karaoke_core::{EntryId, Revision, SongId, install_download, replace_catalog};
use karaoke_library::{Catalog, ScanWarningReason, Song};
use karaoke_protocol::{
    LibraryPage, LibraryQuery, LibrarySong, LibrarySort, LibraryStatus, LibraryWarning,
    LibraryWarningReason, WireRejection,
};
use tokio::sync::mpsc;
use tracing::warn;

use crate::library_worker::Scanned;

use super::Session;

#[cfg(test)]
mod tests;

const PAGE_SIZE: usize = 100;
const WARNING_PREVIEW: usize = 20;

#[derive(Default)]
pub(super) struct Library {
    requests: Option<mpsc::Sender<()>>,
    catalog: Catalog,
    status: LibraryStatus,
    warnings: Vec<LibraryWarning>,
    warning_count: usize,
}

impl Library {
    pub(super) fn configure(&mut self, requests: mpsc::Sender<()>) {
        self.requests = Some(requests);
        self.status = LibraryStatus::Starting;
    }

    pub(super) fn song_ids(&self) -> impl Iterator<Item = &SongId> {
        self.catalog.search("").map(|song| &song.id)
    }

    pub(super) fn request(&self) -> Result<(), WireRejection> {
        self.requests
            .as_ref()
            .ok_or(WireRejection::LibraryUnavailable)?
            .try_send(())
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(()) => WireRejection::Busy,
                mpsc::error::TrySendError::Closed(()) => WireRejection::LibraryUnavailable,
            })
    }

    fn install(&mut self, scan: Scanned) {
        self.status = LibraryStatus::Ready;
        self.catalog = scan.catalog;
        self.warning_count = scan.warnings.len();
        self.warnings = scan
            .warnings
            .into_iter()
            .take(WARNING_PREVIEW)
            .map(|warning| LibraryWarning {
                path: warning.path.to_string_lossy().into_owned(),
                reason: match warning.reason {
                    ScanWarningReason::Unreadable(_) => LibraryWarningReason::Unreadable,
                    ScanWarningReason::NonUtf8 => LibraryWarningReason::NonUtf8,
                    ScanWarningReason::Symlink => LibraryWarningReason::Symlink,
                },
            })
            .collect();
    }
}

impl Session {
    pub(super) fn library_scanned(&mut self, scan: io::Result<Scanned>) {
        let Ok(scan) = scan else {
            self.library.status = LibraryStatus::Failed;
            return;
        };
        let titles = scan
            .catalog
            .search("")
            .map(|song| (song.id.clone(), song.title.clone()))
            .collect();
        match replace_catalog(&self.state, titles) {
            Ok(applied) => {
                self.library.install(scan);
                self.publish(applied);
                // An initially empty scan may not emit a catalog change.
                self.prune_tuning();
            }
            Err(reason) => {
                self.library.status = LibraryStatus::Failed;
                warn!(%reason, revision = self.state.revision().get(), "library publication rejected");
            }
        }
    }

    pub(super) fn publish_download_song(&mut self, id: SongId) -> bool {
        self.publish_queued_download_song(id, &BTreeSet::new())
    }

    pub(super) fn publish_queued_download_song(
        &mut self,
        id: SongId,
        entries: &BTreeSet<EntryId>,
    ) -> bool {
        let Some(title) = id.as_str().strip_suffix(".mp4").map(str::to_owned) else {
            return false;
        };
        self.update_library(None, Some(Song { id, title }), Some(entries))
    }

    pub(super) fn publish_library_change(
        &mut self,
        previous: Option<&SongId>,
        song: Option<Song>,
    ) -> bool {
        self.update_library(previous, song, None)
    }

    fn update_library(
        &mut self,
        previous: Option<&SongId>,
        song: Option<Song>,
        download: Option<&BTreeSet<EntryId>>,
    ) -> bool {
        let mut songs: Vec<_> = self
            .library
            .catalog
            .search("")
            .filter(|entry| {
                Some(&entry.id) != previous && song.as_ref().is_none_or(|new| entry.id != new.id)
            })
            .cloned()
            .collect();
        let queued_download =
            download.and_then(|entries| song.as_ref().map(|song| (entries, song.id.clone())));
        let next_id = song.as_ref().map(|song| song.id.clone());
        songs.extend(song);
        let titles = songs
            .iter()
            .map(|song| (song.id.clone(), song.title.clone()))
            .collect();
        let applied = if let Some((entries, song)) = queued_download {
            install_download(&self.state, titles, &song, entries)
        } else {
            replace_catalog(&self.state, titles)
        };
        match applied {
            Ok(applied) => {
                if let Some(previous) = previous {
                    self.migrate_tuning(previous, next_id.as_ref());
                    self.migrate_subtitles(previous, next_id.as_ref());
                }
                self.library.catalog = Catalog::new(songs);
                self.library.status = LibraryStatus::Ready;
                self.publish(applied);
                true
            }
            Err(reason) => {
                warn!(%reason, "library song publication rejected");
                false
            }
        }
    }

    pub(super) fn browse_reply(
        &self,
        query: &LibraryQuery,
        reply: tokio::sync::oneshot::Sender<LibraryPage>,
    ) {
        if reply.send(self.library_page(query)).is_err() {
            tracing::debug!("library requester disconnected");
        }
    }

    pub(super) fn library_page(&self, query: &LibraryQuery) -> LibraryPage {
        let offset = query.offset.unwrap_or(0);
        let catalog = &self.library.catalog;
        let text = query.q.as_deref().unwrap_or("");
        let folder = query.folder.as_deref();
        let mut songs = match query.sort {
            LibrarySort::TitleAsc => page_songs(catalog.search(text), folder, offset),
            LibrarySort::TitleDesc => page_songs(catalog.search_descending(text), folder, offset),
        };
        let next_offset = if songs.len() > PAGE_SIZE {
            songs.truncate(PAGE_SIZE);
            offset.checked_add(PAGE_SIZE)
        } else {
            None
        };
        LibraryPage {
            catalog_revision: self.state.catalog_revision().map(Revision::get),
            status: self.library.status,
            songs,
            next_offset,
            warning_count: self.library.warning_count,
            warnings: self.library.warnings.clone(),
            folders: catalog.folders().to_vec(),
        }
    }
}

fn page_songs<'a>(
    songs: impl Iterator<Item = &'a Song>,
    folder: Option<&str>,
    offset: usize,
) -> Vec<LibrarySong> {
    songs
        .filter(|song| folder.is_none_or(|folder| song.folder() == folder))
        .skip(offset)
        .take(PAGE_SIZE.saturating_add(1))
        .map(|song| LibrarySong {
            song_id: song.id.as_str().to_owned(),
            title: song.title.clone(),
        })
        .collect()
}
