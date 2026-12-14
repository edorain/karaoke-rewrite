use karaoke_core::{ClientId, Role, SongId};
use karaoke_jobs::{DownloadError, JobId, JobStatus, Jobs, RequestStatus, VideoId};
use karaoke_protocol::{
    Intent, ServerMessage, VERSION, WireDownloadJob, WireDownloadStatus, WireRejection, WireRole,
};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{DownloadWork, Outcome, Session};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Downloads {
    jobs: Jobs,
    worker: Option<mpsc::Sender<DownloadWork>>,
    running: Option<CancellationToken>,
    generation: Option<watch::Sender<u64>>,
}

impl Downloads {
    pub(super) fn configure(&mut self, worker: mpsc::Sender<DownloadWork>) {
        self.worker = Some(worker);
    }

    pub(super) fn enable_scans(&mut self, generation: watch::Sender<u64>) {
        self.generation = Some(generation);
    }

    pub(super) const fn enabled(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn host_queue(&self) -> ServerMessage {
        ServerMessage::DownloadQueue {
            protocol_version: VERSION,
            jobs: self
                .jobs
                .active()
                .map(|(id, video)| WireDownloadJob {
                    job_id: id.get(),
                    video_id: video.as_str().to_owned(),
                })
                .collect(),
        }
    }

    pub(super) fn latest(&self, singer: ClientId) -> Option<ServerMessage> {
        self.jobs.latest(singer).map(frame)
    }

    fn request(&mut self, singer: ClientId, url: &str) -> Result<JobId, WireRejection> {
        if self.worker.as_ref().is_none_or(mpsc::Sender::is_closed) {
            return Err(WireRejection::DownloadUnavailable);
        }
        let video = VideoId::from_url(url).ok_or(WireRejection::InvalidCommand)?;
        self.jobs.request(singer, video).map_err(rejection)
    }

    fn cancel(&mut self, role: Role, id: JobId) -> Result<(), WireRejection> {
        if self.jobs.cancel(role, id).map_err(rejection)?
            && let Some(running) = &self.running
        {
            running.cancel();
        }
        Ok(())
    }
}

impl Session {
    pub(super) fn download_command(
        &mut self,
        singer: ClientId,
        role: Role,
        intent: &Intent,
    ) -> Option<Outcome> {
        match intent {
            Intent::RequestDownload { url } => {
                let id = match self.downloads.request(singer, url) {
                    Ok(id) => id,
                    Err(reason) => return Some(Outcome::Rejected(reason)),
                };
                self.notify_download(id);
            }
            Intent::CancelDownload { job_id } => {
                let id = JobId::new(*job_id);
                if let Err(reason) = self.downloads.cancel(role, id) {
                    return Some(Outcome::Rejected(reason));
                }
                self.notify_download(id);
            }
            Intent::AddToQueue { .. }
            | Intent::RemoveOwnEntry { .. }
            | Intent::RemoveAnyEntry { .. }
            | Intent::Reorder { .. }
            | Intent::ClearQueue
            | Intent::RescanLibrary
            | Intent::RenameSelf { .. }
            | Intent::Skip
            | Intent::Restart
            | Intent::Pause
            | Intent::Resume
            | Intent::SetVolume { .. } => return None,
        }
        self.dispatch_download();
        self.notify_download_host();
        Some(Outcome::Accepted(self.state.revision().get()))
    }

    pub(super) fn download_finished(&mut self, id: JobId, status: JobStatus) {
        if self.downloads.jobs.finish(id, status) {
            self.downloads.running = None;
            tracing::info!(job_id = id.get(), ?status, "download finished");
            self.notify_download(id);
            self.dispatch_download();
            self.notify_download_host();
        }
    }

    pub(super) fn download_installed(&mut self, id: JobId, song: SongId) {
        if !self.downloads.jobs.is_running(id) {
            return;
        }
        let status = if self.publish_download_song(song) {
            if let Some(generation) = &self.downloads.generation {
                let next = generation.borrow().saturating_add(1);
                generation.send_replace(next);
            }
            // Replace any pending pre-install scan with one that sees the new file.
            if let Err(reason) = self.library.request()
                && reason != WireRejection::Busy
            {
                tracing::warn!(%reason, job_id = id.get(), "download catalog refresh unavailable");
            }
            JobStatus::Succeeded
        } else {
            JobStatus::Failed
        };
        self.download_finished(id, status);
    }

    pub(super) fn accepts_scan(&self, generation: u64) -> bool {
        self.downloads
            .generation
            .as_ref()
            .is_none_or(|current| generation >= *current.borrow())
    }

    fn notify_download_host(&mut self) {
        let frame = self.downloads.host_queue();
        self.connections.retain(|_, connection| {
            if connection.role != WireRole::Host
                || connection.outbound.try_send(frame.clone()).is_ok()
            {
                true
            } else {
                connection.cancelled.cancel();
                false
            }
        });
    }

    fn dispatch_download(&mut self) {
        while let Some((id, video)) = self.downloads.jobs.start_next() {
            let cancel = CancellationToken::new();
            let work = DownloadWork {
                id,
                video,
                cancel: cancel.clone(),
            };
            if self
                .downloads
                .worker
                .as_ref()
                .is_some_and(|worker| worker.try_send(work).is_ok())
            {
                self.downloads.running = Some(cancel);
                tracing::info!(job_id = id.get(), "download started");
                self.notify_download(id);
                break;
            }
            if self.downloads.jobs.finish(id, JobStatus::Failed) {
                self.notify_download(id);
            }
        }
    }

    fn notify_download(&mut self, id: JobId) {
        self.connections.retain(|_, connection| {
            let Some(request) = self
                .downloads
                .jobs
                .latest(connection.singer)
                .filter(|request| request.id == id)
            else {
                return true;
            };
            if connection.outbound.try_send(frame(request)).is_ok() {
                true
            } else {
                connection.cancelled.cancel();
                false
            }
        });
    }
}

const fn rejection(error: DownloadError) -> WireRejection {
    match error {
        DownloadError::ClientBusy => WireRejection::DownloadClientBusy,
        DownloadError::Full => WireRejection::Busy,
        DownloadError::Forbidden => WireRejection::Forbidden,
        DownloadError::Missing => WireRejection::DownloadNotActive,
        DownloadError::IdsExhausted => WireRejection::Internal,
    }
}

const fn frame(request: RequestStatus) -> ServerMessage {
    ServerMessage::DownloadStatus {
        protocol_version: VERSION,
        job_id: request.id.get(),
        status: match request.status {
            JobStatus::Pending => WireDownloadStatus::Pending,
            JobStatus::Running => WireDownloadStatus::Running,
            JobStatus::Cancelled => WireDownloadStatus::Cancelled,
            JobStatus::Succeeded => WireDownloadStatus::Succeeded,
            JobStatus::Failed => WireDownloadStatus::Failed,
            JobStatus::TimedOut => WireDownloadStatus::TimedOut,
        },
    }
}
