//! Background media acquisition and installation.
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use karaoke_core::SongId;

use crate::{DownloadOptions, DownloadQuality, JobId, JobStatus, VideoId};
use rustix::process::{Pid, Signal, kill_process_group};
use tempfile::{Builder, TempPath};
use tokio::{
    io::AsyncReadExt,
    process::{ChildStderr, Command},
    runtime::Handle,
    time::{Instant, timeout, timeout_at},
};
use tokio_util::sync::CancellationToken;

const VERSION: &str = "2026.12.06";
const LIMIT: Duration = Duration::from_secs(600);
const DIAGNOSTIC_LIMIT: u64 = 1024;

/// Blocking boundary for obtaining and installing one media item.
pub trait Downloader {
    /// Acquires a playable MP4 and installs it into the library.
    ///
    /// # Errors
    /// Returns the terminal failure, cancellation or timeout status if installation did not occur.
    fn download(&self, run: &Transfer<'_>) -> Result<SongId, JobStatus>;
}

/// Adapter for the approved executable.
#[derive(Debug)]
pub struct YtDlp {
    root: PathBuf,
    binary: String,
}

impl YtDlp {
    /// Enables this adapter only when the executable reports the pinned version.
    pub async fn check(root: PathBuf, binary: String) -> Option<Self> {
        let version = timeout(
            Duration::from_secs(3),
            Command::new(&binary)
                .kill_on_drop(true)
                .arg("--ignore-config")
                .arg("--version")
                .output(),
        )
        .await;
        if version.is_ok_and(|output| {
            output.is_ok_and(|output| {
                output.status.success()
                    && std::str::from_utf8(&output.stdout)
                        .is_ok_and(|value| value.trim() == VERSION)
            })
        }) {
            return Some(Self { root, binary });
        }
        tracing::warn!(expected_version = VERSION, "download tool unavailable");
        None
    }

    fn acquire(&self, transfer: &Transfer<'_>) -> Result<SongId, JobStatus> {
        let root = fs::symlink_metadata(&self.root).map_err(|error| transfer.failed(&error))?;
        if !root.is_dir() {
            tracing::warn!(
                job_id = transfer.work.id.get(),
                "download library root is not a directory"
            );
            return Err(JobStatus::Failed);
        }
        let dir = Builder::new()
            .prefix(".karaoke-download-")
            .tempdir_in(&self.root)
            .map_err(|error| transfer.failed(&error))?;
        let payload = dir.path().join("payload.mp4");
        let title = dir.path().join("title");
        let url = transfer.work.video.watch_url();
        let mut command = self.command(&payload, &title, &url, transfer.options);
        transfer.process(&mut command)?;
        let metadata = fs::symlink_metadata(&payload).map_err(|error| transfer.failed(&error))?;
        if !metadata.is_file() || metadata.len() > (512 << 20_u32) {
            tracing::warn!(
                job_id = transfer.work.id.get(),
                "download size or file type is invalid"
            );
            return Err(JobStatus::Failed);
        }
        transfer.validate(&payload, dir.path())?;
        transfer.check_stop()?;
        let filename = file_name(&title, transfer.work.video.as_str(), transfer.options);
        let id = SongId::new(filename.clone()).ok_or(JobStatus::Failed)?;
        let payload = TempPath::try_from_path(payload).map_err(|error| transfer.failed(&error))?;
        payload
            .persist_noclobber(self.root.join(filename))
            .map_err(|error| transfer.failed(&error.error))?;
        Ok(id)
    }

    fn command(
        &self,
        payload: &Path,
        title: &Path,
        url: &str,
        options: DownloadOptions,
    ) -> Command {
        let format = match options.quality {
            DownloadQuality::Best => "best[ext=mp4]",
            DownloadQuality::UpTo360p => "best[ext=mp4][height<=360]",
            DownloadQuality::UpTo720p => "best[ext=mp4][height<=720]",
        };
        let mut command = Command::new(&self.binary);
        command.args([
            "--ignore-config",
            "--no-playlist",
            "--js-runtimes",
            "node",
            "--no-part",
            "--no-mtime",
            "--max-filesize",
            "512M",
            "--format",
            format,
        ]);
        if options.captions {
            command.args([
                "--embed-subs",
                "--sub-langs",
                "all,-live_chat",
                "--sub-format",
                "vtt/srt/best",
            ]);
        }
        command
            .arg("--output")
            .arg(payload)
            .args(["--print-to-file", "after_move:title"])
            .arg(title)
            .args(["--no-simulate", "--", url]);
        command
    }
}

impl Downloader for YtDlp {
    fn download(&self, run: &Transfer<'_>) -> Result<SongId, JobStatus> {
        self.acquire(run)
    }
}

fn file_name(title_file: &Path, video_id: &str, options: DownloadOptions) -> String {
    let mut title = String::new();
    let result = File::open(title_file).and_then(|file| file.take(1024).read_to_string(&mut title));
    if let Err(error) = result {
        tracing::debug!(%error, "download title unavailable");
        title.clear();
    }
    let sanitized: String = title
        .trim()
        .chars()
        .filter(|&ch| !ch.is_control() && ch != '/')
        .collect();
    let label = if sanitized.trim().is_empty() {
        "YouTube"
    } else {
        sanitized
            .get(..sanitized.floor_char_boundary(220))
            .unwrap_or(&sanitized)
            .trim()
    };
    let quality = match options.quality {
        DownloadQuality::Best => "",
        DownloadQuality::UpTo360p => " 360p",
        DownloadQuality::UpTo720p => " 720p",
    };
    let captions = if options.captions { " cc" } else { "" };
    format!("{label} [{video_id}{quality}{captions}].mp4")
}

/// One claimed job sent to the owned download worker.
#[derive(Debug)]
pub struct DownloadWork {
    /// The shared job identity.
    pub id: JobId,
    /// The validated video identity.
    pub video: VideoId,
    /// Signals host cancellation of this job.
    pub cancel: CancellationToken,
}

/// Worker context for one transfer and its deadline.
#[derive(Debug)]
pub struct Transfer<'a> {
    work: &'a DownloadWork,
    shutdown: &'a CancellationToken,
    runtime: &'a Handle,
    deadline: Instant,
    options: DownloadOptions,
}

impl<'a> Transfer<'a> {
    /// Captures the download deadline at the start of work.
    #[must_use]
    pub fn new(
        work: &'a DownloadWork,
        shutdown: &'a CancellationToken,
        runtime: &'a Handle,
    ) -> Option<Self> {
        Self::with_options(work, shutdown, runtime, DownloadOptions::default())
    }

    /// Captures the deadline and settings for the claimed copy.
    #[must_use]
    pub fn with_options(
        work: &'a DownloadWork,
        shutdown: &'a CancellationToken,
        runtime: &'a Handle,
        options: DownloadOptions,
    ) -> Option<Self> {
        Some(Self {
            work,
            shutdown,
            runtime,
            deadline: Instant::now().checked_add(LIMIT)?,
            options,
        })
    }

    fn failed(&self, error: &io::Error) -> JobStatus {
        tracing::warn!(job_id = self.work.id.get(), %error, "download I/O failed");
        JobStatus::Failed
    }

    fn check_stop(&self) -> Result<(), JobStatus> {
        if self.work.cancel.is_cancelled() || self.shutdown.is_cancelled() {
            return Err(JobStatus::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(JobStatus::TimedOut);
        }
        Ok(())
    }

    fn validate(&self, media: &Path, dir: &Path) -> Result<(), JobStatus> {
        let report = dir.join("probe");
        let output = File::create(&report).map_err(|error| self.failed(&error))?;
        let mut probe = Command::new("ffprobe");
        probe
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-show_entries",
                "stream=codec_type:format=format_name",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(media)
            .stdout(output);
        self.run_command(&mut probe)?;
        let result = fs::read_to_string(report).map_err(|error| self.failed(&error))?;
        if result.lines().any(|line| line == "codec_type=video")
            && result.lines().any(|line| line == "codec_type=audio")
            && result.lines().any(|line| {
                line.strip_prefix("format_name=")
                    .is_some_and(|value| value.split(',').any(|name| name == "mp4"))
            })
        {
            Ok(())
        } else {
            tracing::warn!(job_id = self.work.id.get(), "download is not an MP4 video");
            Err(JobStatus::Failed)
        }
    }

    fn process(&self, command: &mut Command) -> Result<(), JobStatus> {
        self.run_command(command.stdout(Stdio::null()))
    }

    fn run_command(&self, command: &mut Command) -> Result<(), JobStatus> {
        self.check_stop()?;
        self.runtime.block_on(async {
            let mut child = command.process_group(0).stdin(Stdio::null()).stderr(Stdio::piped())
                .kill_on_drop(true).spawn().map_err(|error| self.failed(&error))?;
            let group = child.id().and_then(|id| i32::try_from(id).ok()).and_then(Pid::from_raw);
            let stderr = child.stderr.take().ok_or_else(|| self.failed(&io::Error::other("missing stderr pipe")))?;
            let completion = async { tokio::try_join!(child.wait(), capture_diagnostics(stderr)) };
            // Dropping the wait and stderr reader leaves the child handle available for cleanup.
            let reason = tokio::select! {
                biased;
                () = self.work.cancel.cancelled() => JobStatus::Cancelled,
                () = self.shutdown.cancelled() => JobStatus::Cancelled,
                result = timeout_at(self.deadline, completion) => match result {
                    Ok(Ok((status, _))) if status.success() => return Ok(()),
                    Ok(Ok((status, diagnostic))) => {
                        tracing::warn!(
                            job_id = self.work.id.get(),
                            %status,
                            stderr = ?String::from_utf8_lossy(&diagnostic).trim(),
                            "download subprocess failed"
                        );
                        return Err(JobStatus::Failed);
                    }
                    Ok(Err(error)) => self.failed(&error),
                    Err(_) => JobStatus::TimedOut,
                },
            };
            if let Some(group) = group
                && let Err(error) = kill_process_group(group, Signal::KILL)
                && error != rustix::io::Errno::SRCH
            {
                tracing::warn!(job_id = self.work.id.get(), %error, "download process group cleanup failed");
            }
            if let Err(error) = child.kill().await {
                tracing::warn!(job_id = self.work.id.get(), %error, "download subprocess cleanup failed");
            }
            Err(reason)
        })
    }
}

async fn capture_diagnostics(mut stderr: ChildStderr) -> io::Result<Vec<u8>> {
    let mut diagnostic = Vec::new();
    (&mut stderr)
        .take(DIAGNOSTIC_LIMIT)
        .read_to_end(&mut diagnostic)
        .await?;
    // Drain the remaining output so a verbose child can still finish.
    tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
    Ok(diagnostic)
}

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod tests;

mod search;
pub use search::VideoMatch;
