use std::{io, process::Stdio, time::Duration};

use tokio::{io::AsyncReadExt, process::Command, time::timeout};
use tokio_util::sync::CancellationToken;

use super::{VideoId, YtDlp};

const OUTPUT_LIMIT: u64 = 16 * 1024;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(10);

/// One video found in a metadata-only search.
#[derive(Debug)]
pub struct VideoMatch {
    /// The validated video ID.
    pub video: VideoId,
    /// The title supplied by the provider.
    pub title: String,
}

impl YtDlp {
    /// Searches for up to ten videos with the pinned executable.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the search fails, times out or is cancelled.
    pub async fn search(
        &self,
        terms: &str,
        shutdown: &CancellationToken,
    ) -> io::Result<Vec<VideoMatch>> {
        if shutdown.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let query = format!("ytsearch10:{terms}");
        let mut child = Command::new(&self.binary)
            .args([
                "--ignore-config",
                "--flat-playlist",
                "--simulate",
                "--encoding",
                "utf-8",
                "--socket-timeout",
                "5",
                "--extractor-retries",
                "0",
                "--output-na-placeholder",
                "",
                "--replace-in-metadata",
                "title",
                r"[\x00-\x1f\x7f-\x9f]+",
                " ",
                "--print",
                "%(id)s\t%(title).256s",
                "--",
                &query,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut output = Vec::new();
        let result = tokio::select! {
            biased;
            () = shutdown.cancelled() => Err(io::ErrorKind::Interrupted.into()),
            result = timeout(SEARCH_TIMEOUT, async {
                let size = (&mut stdout).take(OUTPUT_LIMIT + 1).read_to_end(&mut output).await?;
                if u64::try_from(size).is_ok_and(|size| size > OUTPUT_LIMIT) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                if !child.wait().await?.success() {
                    return Err(io::Error::other("search tool exited unsuccessfully"));
                }
                Ok(())
            }) => result.unwrap_or_else(|_elapsed| Err(io::ErrorKind::TimedOut.into())),
        };
        if let Err(error) = result {
            if let Err(cleanup) = child.kill().await {
                tracing::debug!(%cleanup, "search subprocess cleanup failed");
            }
            return Err(error);
        }
        let output = std::str::from_utf8(&output).map_err(io::Error::other)?;
        Ok(output.lines().filter_map(video_match).take(10).collect())
    }
}

fn video_match(line: &str) -> Option<VideoMatch> {
    let (id, title) = line.split_once('\t')?;
    let video = VideoId::from_id(id)?;
    let title = title.trim();
    if title.is_empty() || title.chars().any(char::is_control) {
        return None;
    }
    Some(VideoMatch {
        video,
        title: title.chars().take(256).collect(),
    })
}
