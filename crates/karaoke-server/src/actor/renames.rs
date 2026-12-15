use std::{collections::BTreeSet, io};

use karaoke_core::{ClientId, SongId};
use karaoke_library::{Song, SongRename};
use karaoke_protocol::{WireRejection, WireRole};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{ConnectionId, Outcome, ReceiptRequest, Session};

#[derive(Default)]
pub(super) struct Renames {
    worker: Option<mpsc::Sender<SongRename>>,
    pending: Option<Pending>,
}

struct Pending {
    rename: SongRename,
    singer: ClientId,
    request: ReceiptRequest,
    listeners: BTreeSet<ConnectionId>,
}

impl Renames {
    pub(super) fn configure(&mut self, worker: mpsc::Sender<SongRename>) {
        self.worker = Some(worker);
    }

    pub(super) fn reserves(&self, song: &SongId) -> bool {
        self.pending.as_ref().is_some_and(|pending| {
            song == pending.rename.source() || song == pending.rename.destination()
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

impl Session {
    pub(super) fn start_rename(
        &mut self,
        connection: ConnectionId,
        singer: ClientId,
        request: &ReceiptRequest,
        rename: SongRename,
    ) -> Result<(), WireRejection> {
        if self.renames.pending.is_some() {
            return Err(WireRejection::Busy);
        }
        self.renames
            .worker
            .as_ref()
            .ok_or(WireRejection::LibraryUnavailable)?
            .try_send(rename.clone())
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
                mpsc::error::TrySendError::Closed(_) => WireRejection::LibraryUnavailable,
            })?;
        self.renames.pending = Some(Pending {
            rename,
            singer,
            request: request.clone(),
            listeners: BTreeSet::from([connection]),
        });
        debug!(
            client_id = singer.get(),
            command_id = request.command_id,
            "library rename scheduled"
        );
        Ok(())
    }

    pub(super) fn rename_finished(&mut self, result: io::Result<()>) {
        let Some(Pending {
            rename,
            singer,
            request,
            listeners,
        }) = self.renames.pending.take()
        else {
            return;
        };
        let command_id = request.command_id;
        let outcome = match result {
            Ok(()) if rename.source() == rename.destination() => {
                Outcome::Accepted(self.state.revision().get())
            }
            Ok(()) => {
                let song = Song {
                    id: rename.destination().clone(),
                    title: rename.title().to_owned(),
                };
                if self.publish_library_song(Some(rename.source()), song) {
                    Outcome::Accepted(self.state.revision().get())
                } else {
                    Outcome::Rejected(WireRejection::Internal)
                }
            }
            Err(error) => {
                warn!(client_id = singer.get(), command_id, %error, "library rename failed");
                Outcome::Rejected(if error.kind() == io::ErrorKind::AlreadyExists {
                    WireRejection::LibraryNameConflict
                } else {
                    WireRejection::LibraryRenameFailed
                })
            }
        };
        self.remember(singer, request, outcome);
        for id in listeners {
            self.reply(id, singer, command_id, outcome);
        }
    }
}
