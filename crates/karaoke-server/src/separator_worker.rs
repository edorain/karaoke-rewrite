//! Runs local vocal preparation independently of the playback worker.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::Metadata,
    io,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use karaoke_core::{Revision, SongId};
use karaoke_jobs::Separator;
use karaoke_library::FileMediaStore;
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;

use crate::{
    actor::{Message, SeparatorChannels},
    player_worker::AudioInput,
};

#[derive(Clone, Copy)]
pub(crate) enum Preparation {
    Ready,
    Failed,
    WaitingForSpace,
}

#[derive(Clone)]
pub(crate) struct CatalogUpdate {
    pub(crate) revision: Revision,
    pub(crate) songs: Arc<[SongId]>,
    pub(crate) retry: u64,
}

pub(crate) struct Reconciled {
    pub(crate) revision: Revision,
    pub(crate) ready: BTreeSet<SongId>,
    pub(crate) failed: BTreeSet<SongId>,
    pub(crate) available: bool,
}

pub(crate) fn start(
    workers: &mut JoinSet<io::Result<()>>,
    separator: Separator,
    store: FileMediaStore,
    actor: mpsc::Sender<Message>,
    shutdown: CancellationToken,
) -> (SeparatorChannels, AudioInput) {
    let separator = Arc::new(separator);
    let (prepare, work) = mpsc::channel(1);
    let (catalog, updates) = watch::channel(None);
    let (audio, requests) = mpsc::channel(1);
    let player = AudioInput::new(Arc::clone(&separator), requests);
    workers.spawn_blocking(move || {
        Worker {
            separator: &separator,
            store: &store,
            actor: &actor,
            shutdown: &shutdown,
            available: 0,
            failed: BTreeSet::new(),
            retry: 0,
        }
        .run(work, updates);
        Ok(())
    });
    (
        SeparatorChannels {
            prepare,
            catalog,
            audio,
        },
        player,
    )
}

struct Worker<'a> {
    separator: &'a Separator,
    store: &'a FileMediaStore,
    actor: &'a mpsc::Sender<Message>,
    shutdown: &'a CancellationToken,
    available: u64,
    failed: BTreeSet<PathBuf>,
    retry: u64,
}

enum Work {
    Reconcile(CatalogUpdate),
    Prepare(SongId),
}

impl Worker<'_> {
    fn run(
        mut self,
        mut work: mpsc::Receiver<SongId>,
        mut updates: watch::Receiver<Option<CatalogUpdate>>,
    ) {
        let runtime = Handle::current();
        while let Some(next) = runtime.block_on(async {
            // A catalog refresh takes precedence over a queued preparation.
            tokio::select! {
                biased;
                () = self.shutdown.cancelled() => None,
                update = updates.changed() => {
                    update.ok().and_then(|()| updates.borrow_and_update().clone()).map(Work::Reconcile)
                }
                song = work.recv() => song.map(Work::Prepare),
            }
        }) {
            let message = match next {
                Work::Reconcile(update) => Message::InstrumentalsReconciled(self.reconcile(&update)),
                Work::Prepare(song) => {
                    let status = self.prepare(&runtime, &song);
                    Message::InstrumentalFinished(song, status)
                }
            };
            if self.actor.blocking_send(message).is_err() {
                break;
            }
        }
    }

    fn reconcile(&mut self, update: &CatalogUpdate) -> Reconciled {
        if self.retry != update.retry {
            self.retry = update.retry;
            self.failed.clear();
        }
        let paths: BTreeMap<_, _> = update
            .songs
            .iter()
            .filter_map(|song| {
                match self.store.open_song(song).and_then(|source| source.metadata()) {
                    Ok(version) => Some((song, self.separator.prepared_path(&version))),
                    Err(error) => {
                        tracing::debug!(song_id = song.as_str(), %error, "instrumental source unavailable during reconciliation");
                        None
                    }
                }
            })
            .collect();
        let expected = paths.values().collect();
        let cached = match self.separator.reconcile(&expected) {
            Ok((cached, available)) => {
                self.available = available;
                cached
            }
            Err(error) => {
                tracing::warn!(%error, "instrumental cache reconciliation failed");
                self.available = 0;
                BTreeSet::new()
            }
        };
        self.failed.retain(|path| expected.contains(path));
        tracing::debug!(
            revision = update.revision.get(),
            sources = paths.len(),
            cached = cached.len(),
            available_bytes = self.available,
            "instrumental cache reconciled"
        );
        Reconciled {
            revision: update.revision,
            ready: paths
                .iter()
                .filter(|(_, path)| cached.contains(*path))
                .map(|(song, _)| (*song).clone())
                .collect(),
            failed: paths
                .iter()
                .filter(|(_, path)| self.failed.contains(*path))
                .map(|(song, _)| (*song).clone())
                .collect(),
            available: self.available > 0,
        }
    }

    fn prepare(&mut self, runtime: &Handle, song: &SongId) -> Preparation {
        let version = match self
            .store
            .open_song(song)
            .and_then(|source| source.metadata())
        {
            Ok(version) => version,
            Err(error) => {
                tracing::warn!(song_id = song.as_str(), %error, "instrumental source unavailable");
                return Preparation::Failed;
            }
        };
        let path = self.separator.prepared_path(&version);
        let result = runtime.block_on(self.prepare_with_retry(song, &version, &path));
        match result {
            Ok(size) => {
                self.available = self.available.saturating_sub(size);
                Preparation::Ready
            }
            Err(error) if error.kind() == io::ErrorKind::StorageFull => {
                tracing::info!(song_id = song.as_str(), %error, "instrumental cache is full");
                Preparation::WaitingForSpace
            }
            Err(error) => {
                tracing::warn!(song_id = song.as_str(), %error, "instrumental preparation failed");
                self.failed.insert(path);
                Preparation::Failed
            }
        }
    }

    async fn prepare_with_retry(
        &self,
        song: &SongId,
        version: &Metadata,
        path: &std::path::Path,
    ) -> io::Result<u64> {
        match self.prepare_once(song, version, path).await {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                tracing::debug!(song_id = song.as_str(), %error, "retrying transient separator failure");
                tokio::select! {
                    () = self.shutdown.cancelled() => Err(io::ErrorKind::Interrupted.into()),
                    () = tokio::time::sleep(Duration::from_secs(2)) => self.prepare_once(song, version, path).await,
                }
            }
            result => result,
        }
    }

    async fn prepare_once(
        &self,
        song: &SongId,
        version: &Metadata,
        path: &std::path::Path,
    ) -> io::Result<u64> {
        let source = self.store.open_song(song)?;
        if !Separator::same_source(version, &source.metadata()?) {
            return Err(io::Error::other("source changed before preparation"));
        }
        if path.try_exists()? {
            return Ok(0);
        }
        if self.available == 0 {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let audio = self
            .separator
            .prepare(source, self.available, self.shutdown)
            .await?;
        let current = self.store.open_song(song)?.metadata()?;
        if !Separator::same_source(version, &current) {
            return Err(io::Error::other("source changed during preparation"));
        }
        audio.publish(path)
    }
}
