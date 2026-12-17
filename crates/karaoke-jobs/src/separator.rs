use std::{
    fs::{self, File, Metadata},
    io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use karaoke_core::SongId;
use rustix::process::{Pid, Signal, kill_process_group};
use tempfile::{Builder, TempDir};
use tokio::{process::Command, time::timeout};
use tokio_util::sync::CancellationToken;

const PREPARATION_LIMIT: Duration = Duration::from_secs(600);
const CHECK_LIMIT: Duration = Duration::from_secs(3);
const AUDIO_SIZE_LIMIT: u64 = 512 << 20;

/// Adapter for an opt-in local helper that accepts an opened MP4 on stdin and emits FLAC on stdout.
#[derive(Debug)]
pub struct Separator {
    executable: PathBuf,
    cache: TempDir,
}

impl Separator {
    /// Enables the helper only after its readiness check and an `FFmpeg` check succeed.
    ///
    /// # Errors
    /// Returns an error if the helper, `FFmpeg` or the private cache is unavailable.
    pub async fn check(executable: PathBuf, root: &Path) -> io::Result<Self> {
        let shutdown = CancellationToken::new();
        run_command(
            Command::new(&executable)
                .arg("--check")
                .stdin(Stdio::null())
                .stdout(Stdio::null()),
            &shutdown,
            CHECK_LIMIT,
        )
        .await?;
        run_command(
            Command::new("ffmpeg")
                .arg("-version")
                .stdin(Stdio::null())
                .stdout(Stdio::null()),
            &shutdown,
            CHECK_LIMIT,
        )
        .await?;
        let cache = Builder::new().prefix("karaoke-instrumentals-").tempdir()?;
        if cache
            .path()
            .canonicalize()?
            .starts_with(root.canonicalize()?)
        {
            return Err(io::Error::other(
                "the instrumental cache must be outside the library",
            ));
        }
        Ok(Self { executable, cache })
    }

    /// Returns the private cache path for this exact source version.
    #[must_use]
    pub fn prepared_path(&self, song: &SongId, version: &Metadata) -> PathBuf {
        prepared_path(self.cache.path(), song, version)
    }

    /// Prepares and validates audio in a private staging directory.
    ///
    /// # Errors
    /// Returns an error if the helper fails, produces unusable audio, or exceeds its deadline.
    pub async fn prepare(
        &self,
        source: File,
        shutdown: &CancellationToken,
    ) -> io::Result<PreparedAudio> {
        let staging = Builder::new().tempdir_in(self.cache.path())?;
        let payload = staging.path().join("instrumental.partial");
        let mut command = Command::new(&self.executable);
        command.stdin(source).stdout(File::create(&payload)?);
        run_command(&mut command, shutdown, PREPARATION_LIMIT).await?;
        let size = fs::metadata(&payload)?.len();
        if size == 0 || size > AUDIO_SIZE_LIMIT {
            return Err(io::Error::other("instrumental size out of range"));
        }
        let mut validate = Command::new("ffmpeg");
        validate
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-protocol_whitelist",
                "file",
                "-f",
                "flac",
                "-i",
            ])
            .arg(&payload)
            .args(["-map", "0:a:0", "-f", "null", "-"]);
        run_command(&mut validate, shutdown, PREPARATION_LIMIT).await?;
        Ok(PreparedAudio { staging, payload })
    }
}

/// Validated audio that is still private until the source is rechecked.
#[derive(Debug)]
pub struct PreparedAudio {
    staging: TempDir,
    payload: PathBuf,
}

impl PreparedAudio {
    /// Publishes the validated FLAC under the exact song ID in the private session cache.
    ///
    /// # Errors
    /// Returns an error if the cache path cannot be created or the output cannot be renamed.
    pub fn publish(self, song: &SongId, version: &Metadata) -> io::Result<()> {
        let cache = self
            .staging
            .path()
            .parent()
            .ok_or_else(|| io::Error::other("instrumental cache directory is missing"))?;
        let destination = prepared_path(cache, song, version);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(self.payload, destination)
    }
}

fn prepared_path(cache: &Path, song: &SongId, version: &Metadata) -> PathBuf {
    let version = format!(
        "{}-{}-{}-{}-{}-{}-{}",
        version.dev(),
        version.ino(),
        version.len(),
        version.mtime(),
        version.mtime_nsec(),
        version.ctime(),
        version.ctime_nsec(),
    );
    cache.join("prepared").join(version).join(song.as_str())
}

async fn run_command(
    command: &mut Command,
    shutdown: &CancellationToken,
    deadline: Duration,
) -> io::Result<()> {
    command.stderr(Stdio::null());
    let mut child = command.process_group(0).kill_on_drop(true).spawn()?;
    let group = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw);
    let error = tokio::select! {
        biased;
        () = shutdown.cancelled() => io::Error::from(io::ErrorKind::Interrupted),
        result = timeout(deadline, child.wait()) => match result {
            Ok(Ok(status)) if status.success() => return Ok(()),
            Ok(Ok(status)) => io::Error::other(format!("separator command exited with {status}")),
            Ok(Err(error)) => error,
            Err(_) => io::Error::from(io::ErrorKind::TimedOut),
        },
    };
    if let Some(group) = group
        && let Err(error) = kill_process_group(group, Signal::KILL)
        && error != rustix::io::Errno::SRCH
    {
        tracing::warn!(%error, "separator process group cleanup failed");
    }
    if let Err(error) = child.kill().await {
        tracing::warn!(%error, "separator subprocess cleanup failed");
    }
    Err(error)
}
