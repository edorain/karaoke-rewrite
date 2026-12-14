//! Composition of the owned download worker and its actor mailbox.

use karaoke_jobs::{DownloadRequest, DownloadWork, Downloader, JobId, JobStatus, Transfer};
use tokio::{runtime::Handle, sync::mpsc};
use tokio_util::sync::CancellationToken;

use crate::actor::Message;

pub(crate) struct DownloadTask {
    pub(crate) id: JobId,
    pub(crate) request: DownloadRequest,
    pub(crate) cancel: CancellationToken,
}

/// Runs each claimed job sequentially and reports its outcome to the actor.
pub(crate) fn run<D: Downloader>(
    downloader: &D,
    mut requests: mpsc::Receiver<DownloadTask>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    runtime: &Handle,
) {
    while let Some(task) = requests.blocking_recv() {
        if shutdown.is_cancelled() {
            break;
        }
        let work = DownloadWork {
            id: task.id,
            video: task.request.video,
            cancel: task.cancel,
        };
        let result = Transfer::with_options(&work, shutdown, runtime, task.request.options)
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
