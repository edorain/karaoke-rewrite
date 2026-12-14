//! Composition of the owned download worker and its actor mailbox.

use karaoke_jobs::{DownloadWork, Downloader, JobStatus, Transfer};
use tokio::{runtime::Handle, sync::mpsc};
use tokio_util::sync::CancellationToken;

use crate::actor::Message;

/// Runs each claimed job sequentially and reports its outcome to the actor.
pub(crate) fn run<D: Downloader>(
    downloader: &D,
    mut requests: mpsc::Receiver<DownloadWork>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    runtime: &Handle,
) {
    while let Some(work) = requests.blocking_recv() {
        if shutdown.is_cancelled() {
            break;
        }
        let result = Transfer::new(&work, shutdown, runtime)
            .ok_or(JobStatus::Failed)
            .and_then(|transfer| downloader.download(&transfer));
        if actor
            .blocking_send(Message::DownloadFinished(work.id, result))
            .is_err()
        {
            break;
        }
    }
}
