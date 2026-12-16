//! Runs local vocal preparation independently of the playback worker.

use std::{fs::Metadata, io, os::unix::fs::MetadataExt as _};

use karaoke_core::SongId;
use karaoke_jobs::Separator;
use karaoke_library::FileMediaStore;
use tokio::{runtime::Handle, sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;

use crate::actor::Message;

#[derive(Clone, Copy)]
pub(crate) enum Preparation {
    Ready,
    Failed,
}

pub(crate) fn start(
    workers: &mut JoinSet<io::Result<()>>,
    separator: Separator,
    store: FileMediaStore,
    actor: mpsc::Sender<Message>,
    shutdown: CancellationToken,
) -> mpsc::Sender<SongId> {
    let (jobs, work) = mpsc::channel(1);
    workers.spawn_blocking(move || {
        run(&separator, &store, work, &actor, &shutdown);
        Ok(())
    });
    jobs
}

fn run(
    separator: &Separator,
    store: &FileMediaStore,
    mut work: mpsc::Receiver<SongId>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) {
    let runtime = Handle::current();
    while let Some(song) = work.blocking_recv() {
        if shutdown.is_cancelled() {
            break;
        }
        let result = runtime.block_on(prepare(separator, store, &song, shutdown));
        let status = match result {
            Ok(()) => Preparation::Ready,
            Err(error) => {
                tracing::warn!(song_id = song.as_str(), %error, "instrumental preparation failed");
                Preparation::Failed
            }
        };
        if actor
            .blocking_send(Message::InstrumentalFinished(song, status))
            .is_err()
        {
            break;
        }
    }
}

async fn prepare(
    separator: &Separator,
    store: &FileMediaStore,
    song: &SongId,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    let source = store.open_song(song)?;
    let version = source.metadata()?;
    let audio = separator.prepare(source, shutdown).await?;
    let current = store.open_song(song)?.metadata()?;
    if fingerprint(&version) != fingerprint(&current) {
        return Err(io::Error::other("source changed during preparation"));
    }
    audio.publish(song)
}

fn fingerprint(metadata: &Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        metadata.dev(),
        metadata.ino(),
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
        metadata.ctime(),
        metadata.ctime_nsec(),
    )
}
