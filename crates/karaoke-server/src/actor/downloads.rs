use karaoke_core::{ClientId, Role, SongId};
use karaoke_jobs::{
    DownloadError, DownloadOptions, DownloadQuality, DownloadRequest, JobId, JobStatus, Jobs,
    RequestStatus, VideoId,
};
use karaoke_protocol::{
    Intent, ServerMessage, VERSION, WireDownloadCopy, WireDownloadJob, WireDownloadQuality,
    WireDownloadStatus, WireRejection, WireRole,
};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{DownloadTask, Outcome, Session};

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Downloads {
    jobs: Jobs,
    worker: Option<mpsc::Sender<DownloadTask>>,
    running: Option<CancellationToken>,
    generation: Option<watch::Sender<u64>>,
}

impl Downloads {
    pub(super) fn configure(&mut self, worker: mpsc::Sender<DownloadTask>) {
        self.worker = Some(worker);
    }

    pub(super) fn enable_scans(&mut self, generation: watch::Sender<u64>) {
        self.generation = Some(generation);
    }

    pub(super) const fn enabled(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn host_queue(&self) -> ServerMessage {
        if self
            .jobs
            .active()
            .any(|(_, request)| request.options != DownloadOptions::default())
        {
            return ServerMessage::DownloadQueueWithOptions {
                protocol_version: VERSION,
                jobs: self
                    .jobs
                    .active()
                    .map(|(id, request)| WireDownloadCopy {
                        job_id: id.get(),
                        video_id: request.video.as_str().to_owned(),
                        quality: wire_quality(request.options.quality),
                        captions: request.options.captions,
                    })
                    .collect(),
            };
        }
        ServerMessage::DownloadQueue {
            protocol_version: VERSION,
            jobs: self
                .jobs
                .active()
                .map(|(id, request)| WireDownloadJob {
                    job_id: id.get(),
                    video_id: request.video.as_str().to_owned(),
                })
                .collect(),
        }
    }

    pub(super) fn latest(&self, singer: ClientId) -> impl Iterator<Item = ServerMessage> {
        self.jobs.latest(singer).into_iter().flat_map(frames)
    }

    fn request(
        &mut self,
        singer: ClientId,
        url: &str,
        options: DownloadOptions,
    ) -> Result<JobId, WireRejection> {
        if self.worker.as_ref().is_none_or(mpsc::Sender::is_closed) {
            return Err(WireRejection::DownloadUnavailable);
        }
        let video = VideoId::from_url(url).ok_or(WireRejection::InvalidCommand)?;
        self.jobs
            .request_with_options(singer, DownloadRequest { video, options })
            .map_err(rejection)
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
        let outcome = match intent {
            Intent::RequestDownload { url } => {
                self.downloads
                    .request(singer, url, DownloadOptions::default())
            }
            Intent::RequestDownloadWithOptions {
                url,
                quality,
                captions,
            } => {
                let options = DownloadOptions {
                    quality: download_quality(*quality),
                    captions: *captions,
                };
                self.downloads.request(singer, url, options)
            }
            Intent::CancelDownload { job_id } => {
                let id = JobId::new(*job_id);
                self.downloads.cancel(role, id).map(|()| id)
            }
            Intent::AddToQueue { .. }
            | Intent::RemoveOwnEntry { .. }
            | Intent::RemoveAnyEntry { .. }
            | Intent::Reorder { .. }
            | Intent::ClearQueue
            | Intent::RescanLibrary
            | Intent::RenameSong { .. }
            | Intent::DeleteSong { .. }
            | Intent::RenameSelf { .. }
            | Intent::Skip
            | Intent::Restart
            | Intent::Pause
            | Intent::Resume
            | Intent::SelectAudio { .. }
            | Intent::SetVolume { .. } => return None,
        };
        match outcome {
            Ok(id) => self.notify_download(id),
            Err(reason) => return Some(Outcome::Rejected(reason)),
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
        self.connections.retain(|id, connection| {
            if connection.role != WireRole::Host
                || connection.outbound.try_send(frame.clone()).is_ok()
            {
                true
            } else {
                connection.cancelled.cancel();
                self.edits.disconnect(*id);
                false
            }
        });
    }

    fn dispatch_download(&mut self) {
        while let Some((id, request)) = self.downloads.jobs.start_next_with_options() {
            let cancel = CancellationToken::new();
            let work = DownloadTask {
                id,
                request,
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
            if frames(request).all(|frame| connection.outbound.try_send(frame).is_ok()) {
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
        DownloadError::Full => WireRejection::DownloadQueueFull,
        DownloadError::Forbidden => WireRejection::Forbidden,
        DownloadError::Missing => WireRejection::DownloadNotActive,
        DownloadError::IdsExhausted => WireRejection::Internal,
    }
}

fn frames(request: &RequestStatus) -> impl Iterator<Item = ServerMessage> {
    let status = ServerMessage::DownloadStatus {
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
    };
    let details = match request.status {
        JobStatus::Cancelled | JobStatus::Failed | JobStatus::TimedOut => {
            let copy = &request.request;
            Some(ServerMessage::DownloadDetails {
                protocol_version: VERSION,
                copy: WireDownloadCopy {
                    job_id: request.id.get(),
                    video_id: copy.video.as_str().to_owned(),
                    quality: wire_quality(copy.options.quality),
                    captions: copy.options.captions,
                },
            })
        }
        JobStatus::Pending | JobStatus::Running | JobStatus::Succeeded => None,
    };
    std::iter::once(status).chain(details)
}

const fn wire_quality(quality: DownloadQuality) -> WireDownloadQuality {
    match quality {
        DownloadQuality::Best => WireDownloadQuality::Best,
        DownloadQuality::UpTo360p => WireDownloadQuality::UpTo360p,
        DownloadQuality::UpTo720p => WireDownloadQuality::UpTo720p,
    }
}

const fn download_quality(quality: WireDownloadQuality) -> DownloadQuality {
    match quality {
        WireDownloadQuality::Best => DownloadQuality::Best,
        WireDownloadQuality::UpTo360p => DownloadQuality::UpTo360p,
        WireDownloadQuality::UpTo720p => DownloadQuality::UpTo720p,
    }
}
