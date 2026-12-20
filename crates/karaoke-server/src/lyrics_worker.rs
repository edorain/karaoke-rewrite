//! Bounded LRCLIB retrieval worker.
use crate::actor::Message;
use karaoke_core::PlayToken;
use karaoke_protocol::{LyricStatus, RetrievedLyrics, decode_lyric_candidates};
use std::{io, time::Duration};
use tokio::{process::Command, sync::mpsc, time::Instant};
use tokio_util::sync::CancellationToken;

pub(crate) struct Lookup {
    pub(crate) token: PlayToken,
    pub(crate) query: String,
}

pub(crate) async fn run(
    mut requests: mpsc::Receiver<Lookup>,
    actor: mpsc::Sender<Message>,
    shutdown: CancellationToken,
) -> io::Result<()> {
    let mut available = Some(Instant::now());
    while let Some(request) = tokio::select! {
        () = shutdown.cancelled() => None,
        request = requests.recv() => request,
    } {
        let result = if available.is_none_or(|deadline| Instant::now() < deadline) {
            Err(LyricStatus::RateLimited)
        } else {
            let (result, delay) = tokio::select! {
                () = shutdown.cancelled() => break,
                result = lookup(&request.query) => result,
            };
            available = Instant::now().checked_add(delay);
            result
        };
        if actor
            .send(Message::LyricsFound(request, result))
            .await
            .is_err()
        {
            break;
        }
    }
    Ok(())
}

async fn lookup(query: &str) -> (Result<Vec<RetrievedLyrics>, LyricStatus>, Duration) {
    let output = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--max-time",
            "12",
            "--max-filesize",
            "4194304",
            "--user-agent",
            "karaoke-rewrite/0.0.0 (https://github.com/edorain/karaoke-rewrite)",
            "--get",
            "--data-urlencode",
            &format!("q={query}"),
            "--write-out",
            "\n%{http_code}\n%header{retry-after}\n%{content_type}",
            "https://lrclib.net/api/search",
        ])
        .kill_on_drop(true)
        .output()
        .await;
    let delay = Duration::from_millis(350);
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            tracing::warn!(%error, "could not launch lyrics retrieval");
            return (Err(LyricStatus::Failed), delay);
        }
    };
    if !output.status.success() {
        tracing::debug!(exit_code = ?output.status.code(), "LRCLIB HTTPS request failed");
        let status = match output.status.code() {
            Some(28_i32) => LyricStatus::Timeout,
            Some(63_i32) => LyricStatus::InvalidResponse,
            _ => LyricStatus::Failed,
        };
        return (Err(status), delay);
    }
    parse_response(&output.stdout)
}

fn parse_response(bytes: &[u8]) -> (Result<Vec<RetrievedLyrics>, LyricStatus>, Duration) {
    let delay = Duration::from_millis(350);
    let Ok(body) = std::str::from_utf8(bytes) else {
        return (Err(LyricStatus::InvalidResponse), delay);
    };
    let Some((body, content_type)) = body.rsplit_once('\n') else {
        return (Err(LyricStatus::InvalidResponse), delay);
    };
    let Some((body, retry)) = body.rsplit_once('\n') else {
        return (Err(LyricStatus::InvalidResponse), delay);
    };
    let Some((body, status)) = body.rsplit_once('\n') else {
        return (Err(LyricStatus::InvalidResponse), delay);
    };
    if matches!(status, "429" | "503") {
        let seconds = retry.trim().parse::<u64>().unwrap_or(60).max(1);
        return (Err(LyricStatus::RateLimited), retry_delay(seconds));
    }
    if status != "200" {
        return (Err(LyricStatus::Failed), delay);
    }
    if !content_type
        .split(';')
        .next()
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
    {
        return (Err(LyricStatus::InvalidResponse), delay);
    }
    (
        decode_lyric_candidates(body.as_bytes()).map_err(|error| {
            tracing::debug!(%error, "invalid LRCLIB response");
            LyricStatus::InvalidResponse
        }),
        delay,
    )
}

fn retry_delay(seconds: u64) -> Duration {
    let mut bytes = [0_u8; 1];
    if let Err(error) = getrandom::fill(&mut bytes) {
        tracing::debug!(%error, "could not randomize LRCLIB retry delay");
    }
    let jitter = u64::from(bytes.first().copied().unwrap_or_default())
        .saturating_mul(30)
        .checked_div(255)
        .unwrap_or_default();
    Duration::from_secs(
        seconds
            .saturating_add(
                seconds
                    .saturating_mul(jitter)
                    .checked_div(100)
                    .unwrap_or_default(),
            )
            .saturating_add(1),
    )
}

#[cfg(test)]
mod tests {
    use super::{LyricStatus, parse_response};
    use std::time::Duration;

    #[test]
    fn rate_limits_and_malformed_provider_responses_are_distinct() {
        let (result, delay) = parse_response(b"edge error\n429\n120\ntext/plain");
        assert_eq!(result, Err(LyricStatus::RateLimited));
        assert!(delay >= Duration::from_secs(120));
        assert_eq!(
            parse_response(b"[]\n200\n\ntext/html").0,
            Err(LyricStatus::InvalidResponse)
        );
        assert_eq!(
            parse_response(b"not json\n200\n\napplication/json").0,
            Err(LyricStatus::InvalidResponse)
        );
        assert_eq!(
            parse_response(b"[]\n200\n\napplication/json; charset=utf-8")
                .0
                .unwrap(),
            Vec::new()
        );
    }
}
