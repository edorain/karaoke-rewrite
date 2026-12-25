//! Deterministic, session-scoped download admission and job transitions.

use std::collections::BTreeMap;

use karaoke_core::{ClientId, Role};

mod downloader;
mod loudness;
mod separator;

pub use downloader::{DownloadWork, Downloader, Transfer, VideoMatch, YtDlp};
pub use loudness::{
    Loudness, LoudnessFormat, WAVEFORM_POINTS, analyze_loudness, analyze_loudness_raw, envelope,
};

pub use separator::{PreparedAudio, Separator};

const MAX_JOBS: usize = 8;

/// An identifier for one `YouTube` video.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VideoId(String);

impl VideoId {
    /// Extracts a single video ID from a supported HTTPS watch or share link.
    #[must_use]
    pub fn from_url(url: &str) -> Option<Self> {
        let url = url.trim();
        if url.len() > 2048 || url.bytes().any(|byte| byte.is_ascii_control()) {
            return None;
        }
        let without_fragment = url.split('#').next()?;
        let (path, query) = without_fragment
            .split_once('?')
            .unwrap_or((without_fragment, ""));
        let mut video = None;
        for field in query.split('&') {
            let (key, value) = field.split_once('=').unwrap_or((field, ""));
            match key {
                "list" => return None,
                "v" if video.replace(value).is_some() => return None,
                _ => {}
            }
        }
        let id = match path {
            "https://youtube.com/watch"
            | "https://www.youtube.com/watch"
            | "https://m.youtube.com/watch" => video?,
            _ if video.is_none() => path.strip_prefix("https://youtu.be/")?,
            _ => return None,
        };
        Self::from_id(id)
    }

    fn from_id(id: &str) -> Option<Self> {
        if id.len() == 11
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Some(Self(id.to_owned()));
        }
        None
    }

    /// The canonical watch URL for this video.
    #[must_use]
    pub fn watch_url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.as_str())
    }

    /// The canonical identifier, containing only ASCII URL-safe characters.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The resolution limit for a single audio-and-video MP4.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DownloadQuality {
    /// The best available combined MP4.
    #[default]
    Best,
    /// The best available combined MP4 up to 360 pixels high.
    UpTo360p,
    /// The best available combined MP4 up to 720 pixels high.
    UpTo720p,
}

/// Settings that distinguish copies of one video.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DownloadOptions {
    /// Requested quality ceiling.
    pub quality: DownloadQuality,
    /// Whether to include available creator captions.
    pub captions: bool,
}

/// The video and settings for one shared download.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DownloadRequest {
    /// The validated video ID.
    pub video: VideoId,
    /// Settings for this copy of the video.
    pub options: DownloadOptions,
}

/// A unique download job within the current session.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct JobId(u64);

impl JobId {
    /// Identifies a job by its wire value.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the value used in wire messages and logs.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Status of the client's latest download request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JobStatus {
    /// Waiting behind an active download.
    Pending,
    /// An owned worker is handling the download.
    Running,
    /// A cancelled worker has finished cleaning up.
    Cancelled,
    /// The media was installed and published to the catalog.
    Succeeded,
    /// An attempt failed.
    Failed,
    /// The worker reached its deadline.
    TimedOut,
}

impl JobStatus {
    /// Returns whether the request can still consume work.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Pending | Self::Running)
    }
}

/// Latest tracked request for one client.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RequestStatus {
    /// The shared job ID.
    pub id: JobId,
    /// The current state of that job.
    pub status: JobStatus,
    /// The validated copy selected by this requester, retained for feedback and retry.
    pub request: DownloadRequest,
}

/// Reason an attempted request or cancellation was rejected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DownloadError {
    /// This client already has an active request.
    ClientBusy,
    /// All distinct job slots are occupied.
    Full,
    /// The caller is not the local host.
    Forbidden,
    /// There is no active job of that ID.
    Missing,
    /// No more IDs can be issued in this session.
    IdsExhausted,
}

/// Pending and running jobs, with a bounded latest-request record per singer.
#[derive(Debug, Default)]
pub struct Jobs {
    last_id: u64,
    running: Option<JobId>,
    active: BTreeMap<JobId, DownloadRequest>,
    latest: BTreeMap<ClientId, RequestStatus>,
}

impl Jobs {
    /// Returns a client's latest request, including terminal outcomes.
    #[must_use]
    pub fn latest(&self, client: ClientId) -> Option<&RequestStatus> {
        self.latest.get(&client)
    }

    /// Iterates active jobs in their original request order.
    pub fn active(&self) -> impl Iterator<Item = (JobId, &DownloadRequest)> {
        self.active.iter().map(|(&id, request)| (id, request))
    }

    /// Returns whether a result can be applied to the running job.
    #[must_use]
    pub fn is_running(&self, id: JobId) -> bool {
        self.running == Some(id)
    }

    /// Admits one request, coalescing by video ID before checking global capacity.
    ///
    /// # Errors
    /// Rejects a different active request for this client, a full queue or exhausted IDs.
    pub fn request(&mut self, client: ClientId, video: VideoId) -> Result<JobId, DownloadError> {
        self.request_with_options(
            client,
            DownloadRequest {
                video,
                options: DownloadOptions::default(),
            },
        )
    }

    /// Admits a request, sharing a job only when its video and settings match.
    ///
    /// # Errors
    /// Rejects a different active request for this client, a full queue or exhausted IDs.
    pub fn request_with_options(
        &mut self,
        client: ClientId,
        request: DownloadRequest,
    ) -> Result<JobId, DownloadError> {
        let existing = self
            .active
            .iter()
            .find_map(|(&id, current)| (*current == request).then_some(id));
        if let Some(current) = self.latest(client).filter(|item| item.status.is_active()) {
            return (existing == Some(current.id))
                .then_some(current.id)
                .ok_or(DownloadError::ClientBusy);
        }
        let id = if let Some(id) = existing {
            id
        } else {
            if self.active.len() >= MAX_JOBS {
                return Err(DownloadError::Full);
            }
            let next = self
                .last_id
                .checked_add(1)
                .ok_or(DownloadError::IdsExhausted)?;
            let id = JobId::new(next);
            self.last_id = next;
            // The worker needs the copy while each requester retains their outcome.
            self.active.insert(id, request.clone());
            id
        };
        let status = if self.running == Some(id) {
            JobStatus::Running
        } else {
            JobStatus::Pending
        };
        self.latest.insert(
            client,
            RequestStatus {
                id,
                status,
                request,
            },
        );
        Ok(id)
    }

    /// Claims the oldest pending job when there is no running job.
    pub fn start_next(&mut self) -> Option<(JobId, VideoId)> {
        self.start_next_with_options()
            .map(|(id, request)| (id, request.video))
    }

    /// Claims the next pending download with its acquisition settings.
    pub fn start_next_with_options(&mut self) -> Option<(JobId, DownloadRequest)> {
        if self.running.is_some() {
            return None;
        }
        let (&id, request) = self.active.first_key_value()?;
        let request = request.clone();
        self.running = Some(id);
        self.update(id, JobStatus::Running);
        Some((id, request))
    }

    /// Cancels a pending job immediately or asks the caller to signal the running worker.
    ///
    /// # Errors
    /// Rejects guests and unknown or completed jobs.
    pub fn cancel(&mut self, role: Role, id: JobId) -> Result<bool, DownloadError> {
        if role != Role::Host {
            return Err(DownloadError::Forbidden);
        }
        if self.running == Some(id) {
            return Ok(true);
        }
        self.active.remove(&id).ok_or(DownloadError::Missing)?;
        self.update(id, JobStatus::Cancelled);
        Ok(false)
    }

    /// Records a terminal result for the currently running job.
    pub fn finish(&mut self, id: JobId, status: JobStatus) -> bool {
        if self.running != Some(id) || status.is_active() {
            return false;
        }
        self.running = None;
        self.active.remove(&id);
        self.update(id, status);
        true
    }

    fn update(&mut self, id: JobId, status: JobStatus) {
        for item in self.latest.values_mut().filter(|item| item.id == id) {
            item.status = status;
        }
    }
}
