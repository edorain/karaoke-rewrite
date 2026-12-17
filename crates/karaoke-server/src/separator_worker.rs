//! Runs local vocal preparation independently of the playback worker.

use std::{io, sync::Arc};

use karaoke_core::SongId;
use karaoke_jobs::Separator;
use karaoke_library::FileMediaStore;
use tokio::{runtime::Handle, sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;

use crate::{
    actor::{Message, SeparatorChannels},
    player_worker::AudioInput,
};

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
) -> (SeparatorChannels, AudioInput) {
    let separator = Arc::new(separator);
    let (prepare, work) = mpsc::channel(1);
    let (audio, requests) = mpsc::channel(1);
    let player = AudioInput::new(Arc::clone(&separator), requests);
    workers.spawn_blocking(move || {
        run(&separator, &store, work, &actor, &shutdown);
        Ok(())
    });
    (SeparatorChannels { prepare, audio }, player)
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
    if separator.prepared_path(song, &version) != separator.prepared_path(song, &current) {
        return Err(io::Error::other("source changed during preparation"));
    }
    audio.publish(song, &version)
}
