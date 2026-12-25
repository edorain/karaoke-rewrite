use std::{collections::BTreeSet, io};

use karaoke_core::{ClientId, SongId};
use karaoke_library::{Song, SongRename};
use karaoke_protocol::{Intent, WireRejection, WireRole};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{ConnectionId, Outcome, ReceiptRequest, Session};

#[derive(Default)]
pub(super) struct Renames(Option<mpsc::Sender<SongRename>>);

impl Renames {
    pub(super) fn configure(&mut self, worker: mpsc::Sender<SongRename>) {
        self.0 = Some(worker);
    }
}

#[derive(Default)]
pub(super) struct Edits {
    deletes: Option<mpsc::Sender<SongId>>,
    pending: Option<Pending>,
}

#[derive(Debug)]
enum Edit {
    Rename(SongRename),
    Delete(SongId),
}

struct Pending {
    edit: Edit,
    singer: ClientId,
    request: ReceiptRequest,
    listeners: BTreeSet<ConnectionId>,
}

impl Edits {
    pub(super) const fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
    pub(super) fn reserves(&self, song: &SongId) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| match &pending.edit {
                Edit::Rename(rename) => song == rename.source() || song == rename.destination(),
                Edit::Delete(source) => song == source,
            })
    }

    pub(super) fn retry(
        &mut self,
        singer: ClientId,
        role: WireRole,
        connection: ConnectionId,
        request: &ReceiptRequest,
    ) -> Option<Result<(), WireRejection>> {
        let pending = self.pending.as_mut().filter(|pending| {
            pending.singer == singer && pending.request.command_id == request.command_id
        })?;
        if role != WireRole::Host {
            return Some(Err(WireRejection::Forbidden));
        }
        if pending.request != *request {
            return Some(Err(WireRejection::Conflict));
        }
        pending.listeners.insert(connection);
        Some(Ok(()))
    }

    pub(super) fn disconnect(&mut self, connection: ConnectionId) {
        if let Some(pending) = &mut self.pending {
            pending.listeners.remove(&connection);
        }
    }
}

fn send_edit<T>(worker: Option<&mpsc::Sender<T>>, edit: T) -> Result<(), WireRejection> {
    worker
        .ok_or(WireRejection::LibraryUnavailable)?
        .try_send(edit)
        .map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
            mpsc::error::TrySendError::Closed(_) => WireRejection::LibraryUnavailable,
        })
}

impl Session {
    pub(super) fn configure_deletes(&mut self, worker: mpsc::Sender<SongId>) {
        self.edits.deletes = Some(worker);
    }

    pub(super) fn start_edit(
        &mut self,
        connection: ConnectionId,
        singer: ClientId,
        role: WireRole,
        request: &ReceiptRequest,
    ) -> Result<(), WireRejection> {
        let edit = self.checked_edit(role, &request.command)?;
        if self.edits.pending.is_some() || self.lyrics.installing.is_some() {
            return Err(WireRejection::Busy);
        }
        match &edit {
            Edit::Rename(rename) => send_edit(self.renames.0.as_ref(), rename.clone())?,
            Edit::Delete(song) => send_edit(self.edits.deletes.as_ref(), song.clone())?,
        }
        debug!(
            client_id = singer.get(),
            command_id = request.command_id,
            ?edit,
            "library edit scheduled"
        );
        self.edits.pending = Some(Pending {
            edit,
            singer,
            request: request.clone(),
            listeners: BTreeSet::from([connection]),
        });
        Ok(())
    }

    fn checked_edit(&self, role: WireRole, intent: &Intent) -> Result<Edit, WireRejection> {
        Ok(match intent {
            Intent::RenameSong { song_id, title } => {
                let rename = SongId::new(song_id.clone())
                    .and_then(|source| SongRename::new(source, title.clone()))
                    .ok_or(WireRejection::InvalidCommand)?;
                self.state
                    .check_song_rename(role.into(), rename.source(), rename.destination())?;
                Edit::Rename(rename)
            }
            Intent::DeleteSong { song_id } => {
                let song = SongId::new(song_id.clone()).ok_or(WireRejection::InvalidCommand)?;
                self.state.check_song_delete(role.into(), &song)?;
                Edit::Delete(song)
            }
            Intent::AddToQueue { .. }
            | Intent::RemoveOwnEntry { .. }
            | Intent::RemoveAnyEntry { .. }
            | Intent::Reorder { .. }
            | Intent::ClearQueue
            | Intent::RescanLibrary
            | Intent::RequestDownload { .. }
            | Intent::RequestDownloadWithOptions { .. }
            | Intent::RequestDownloadAndQueue { .. }
            | Intent::CancelDownload { .. }
            | Intent::RenameSelf { .. }
            | Intent::SelectPicture { .. }
            | Intent::Skip
            | Intent::UndoSkip
            | Intent::Restart
            | Intent::Pause
            | Intent::Resume
            | Intent::Seek { .. }
            | Intent::SelectAudio { .. }
            | Intent::SetPitch { .. }
            | Intent::SetTempo { .. }
            | Intent::SetVideoOffset { .. }
            | Intent::SetLyricOffset { .. }
            | Intent::SetPracticeLoop { .. }
            | Intent::ClearPracticeLoop { .. }
            | Intent::SelectSubtitle { .. }
            | Intent::FindLyrics { .. }
            | Intent::ChooseLyrics { .. }
            | Intent::SetNormalizationParameter { .. }
            | Intent::ResetNormalization
            | Intent::SetNormalization { .. }
            | Intent::SetJoinQr { .. }
            | Intent::SetVolume { .. } => return Err(WireRejection::InvalidCommand),
        })
    }

    pub(super) fn rename_finished(&mut self, result: io::Result<()>) {
        self.edit_finished(result);
    }

    pub(super) fn delete_finished(&mut self, result: io::Result<()>) {
        self.edit_finished(result);
    }

    fn edit_finished(&mut self, result: io::Result<()>) {
        let Some(Pending {
            edit,
            singer,
            request,
            listeners,
        }) = self.edits.pending.take()
        else {
            return;
        };
        let command_id = request.command_id;
        let outcome = match result {
            Ok(()) if self.publish_edit(&edit) => Outcome::Accepted(self.state.revision().get()),
            Ok(()) => Outcome::Rejected(WireRejection::Internal),
            Err(error) => {
                warn!(client_id = singer.get(), command_id, ?edit, %error, "library edit failed");
                Outcome::Rejected(match edit {
                    Edit::Rename(_) if error.kind() == io::ErrorKind::AlreadyExists => {
                        WireRejection::LibraryNameConflict
                    }
                    Edit::Rename(_) => WireRejection::LibraryRenameFailed,
                    Edit::Delete(_) => WireRejection::LibraryDeleteFailed,
                })
            }
        };
        self.remember(singer, request, outcome);
        for id in listeners {
            self.reply(id, singer, command_id, outcome);
        }
    }

    fn publish_edit(&mut self, edit: &Edit) -> bool {
        match edit {
            Edit::Rename(rename) if rename.source() == rename.destination() => true,
            Edit::Rename(rename) => Song::from_id(rename.destination().clone())
                .is_some_and(|song| self.publish_library_change(Some(rename.source()), Some(song))),
            Edit::Delete(song) => self.publish_library_change(Some(song), None),
        }
    }
}
