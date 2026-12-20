//! Offline measurement of a source audio track.

use std::{fs::File, io, process::Stdio, time::Duration};

use karaoke_core::NormalizationSettings;
use tokio::{io::AsyncReadExt as _, process::Command, time::timeout};
use tokio_util::sync::CancellationToken;

const REPORT_LIMIT: u64 = 16 * 1024 * 1024;
const MEASUREMENT_LIMIT: Duration = Duration::from_secs(600);

/// Whole-track measurements and the study's smoothed gain, in millidecibels.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Loudness {
    /// Integrated loudness, in tenths of a LUFS.
    pub integrated_tenths: i32,
    /// Loudness range, in tenths of a LU.
    pub range_tenths: i32,
    /// True peak, in tenths of a dBTP; silence has no finite peak.
    pub peak_tenths: Option<i32>,
    /// Gain points at one-second intervals, starting at one second.
    pub gains: Vec<i32>,
}

/// Container format of an opened audio source.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoudnessFormat {
    /// The primary audio of a library MP4.
    Mp4,
    /// A prepared instrumental FLAC.
    Flac,
}

/// Measures the primary audio of an already opened media file with `FFmpeg`.
///
/// # Errors
/// Returns an error for unavailable audio, invalid measurements, cancellation,
/// excessive output, or a failed or timed-out subprocess.
pub async fn analyze_loudness(
    source: File,
    format: LoudnessFormat,
    shutdown: &CancellationToken,
) -> io::Result<Loudness> {
    analyze_loudness_raw(source, format, shutdown)
        .await
        .map(|(analysis, _)| analysis)
}

/// Measures loudness and retains the raw one-second levels for reprocessing.
///
/// # Errors
/// Returns an error when the source cannot be analyzed.
pub async fn analyze_loudness_raw(
    source: File,
    format: LoudnessFormat,
    shutdown: &CancellationToken,
) -> io::Result<(Loudness, Vec<i32>)> {
    let demuxer = match format {
        LoudnessFormat::Mp4 => "mov",
        LoudnessFormat::Flac => "flac",
    };
    let mut child = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-v",
            "info",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            demuxer,
            "-i",
            "/proc/self/fd/0",
            "-map",
            "0:a:0",
            "-af",
            "aresample=async=1:first_pts=0,ebur128=peak=true",
            "-f",
            "null",
            "-",
        ])
        .stdin(source)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stderr = child.stderr.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let mut report = Vec::new();
    tokio::select! {
        () = shutdown.cancelled() => return Err(io::ErrorKind::Interrupted.into()),
        result = timeout(MEASUREMENT_LIMIT, async {
            stderr.take(REPORT_LIMIT.saturating_add(1)).read_to_end(&mut report).await?;
            if u64::try_from(report.len()).map_err(io::Error::other)? > REPORT_LIMIT {
                return Err(io::Error::other("loudness report exceeds limit"));
            }
            if !child.wait().await?.success() {
                return Err(io::Error::other("FFmpeg loudness analysis failed"));
            }
            Ok(())
        }) => result.map_err(|elapsed| io::Error::new(io::ErrorKind::TimedOut, elapsed))??,
    }
    parse_raw(&String::from_utf8_lossy(&report))
}

#[cfg(test)]
fn parse(report: &str) -> io::Result<Loudness> {
    parse_raw(report).map(|(analysis, _)| analysis)
}

fn parse_raw(report: &str) -> io::Result<(Loudness, Vec<i32>)> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid loudness report");
    let mut levels = Vec::new();
    let (frames, summary) = report.rsplit_once("Summary:").ok_or_else(invalid)?;
    for line in frames
        .lines()
        .filter(|line| line.starts_with("[Parsed_ebur128_"))
    {
        let Some(time) = value(line, "t:").and_then(|time| time.parse::<f64>().ok()) else {
            continue;
        };
        if (time - time.round()).abs() < 0.025_f64 && time >= 0.975_f64 {
            levels.push(tenths(value(line, "S:").ok_or_else(invalid)?).ok_or_else(invalid)?);
        }
    }
    let integrated_tenths = value(summary, "I:").and_then(tenths).ok_or_else(invalid)?;
    let range_tenths = value(summary, "LRA:")
        .and_then(tenths)
        .ok_or_else(invalid)?;
    let peak = value(summary, "Peak:").ok_or_else(invalid)?;
    let peak_tenths = if peak == "-inf" {
        None
    } else {
        Some(tenths(peak).ok_or_else(invalid)?)
    };
    if levels.is_empty() {
        levels.push(integrated_tenths);
    }
    Ok((
        Loudness {
            integrated_tenths,
            range_tenths,
            peak_tenths,
            gains: envelope(&levels, NormalizationSettings::default()),
        },
        levels,
    ))
}

fn value<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    line.split_once(label)?.1.split_whitespace().next()
}

fn tenths(number: &str) -> Option<i32> {
    let (whole, fraction) = number.split_once('.')?;
    let whole = whole.parse::<i32>().ok()?.checked_mul(10)?;
    let fraction = fraction.parse::<i32>().ok()?;
    if fraction > 9_i32 {
        return None;
    }
    if number.starts_with('-') {
        whole.checked_sub(fraction)
    } else {
        whole.checked_add(fraction)
    }
}

#[cfg(test)]
fn smooth(levels: &[i32]) -> Vec<i32> {
    envelope(levels, NormalizationSettings::default())
}

/// Builds gain points from previously measured short-term loudness.
/// Invalid settings produce no gain points.
#[must_use]
pub fn envelope(levels: &[i32], settings: NormalizationSettings) -> Vec<i32> {
    if !settings.valid() {
        return Vec::new();
    }
    let radius = usize::try_from(settings.smoothing / 2_i32).unwrap_or_default();
    let points: Vec<_> = levels
        .iter()
        .map(|&level| {
            if level < settings.quiet {
                0_i32
            } else {
                settings
                    .target
                    .saturating_sub(level)
                    .clamp(settings.reduction.saturating_neg(), settings.boost)
            }
        })
        .collect();
    points
        .iter()
        .enumerate()
        .filter_map(|(index, _)| {
            let window = points.get(
                index.saturating_sub(radius)
                    ..index
                        .saturating_add(radius)
                        .saturating_add(1)
                        .min(points.len()),
            )?;
            let sum = window.iter().sum::<i32>().saturating_mul(100);
            let count = i32::try_from(window.len()).ok()?;
            sum.saturating_add(sum.signum().saturating_mul(count / 2))
                .checked_div(count)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_smooths_bounded_gain_and_does_not_boost_silence() {
        let levels = [-600_i32; 15];
        assert_eq!(smooth(&levels), vec![0_i32; 15]);
        assert_eq!(smooth(&[-350_i32; 15]), vec![6_000_i32; 15]);
        assert_eq!(smooth(&[-20_i32; 15]), vec![-12_000_i32; 15]);
        let levels = [
            -350_i32, -350_i32, -350_i32, -350_i32, -20_i32, -20_i32, -20_i32, -20_i32,
        ];
        assert_eq!(
            smooth(&levels),
            vec![
                6_000_i32,
                2_400_i32,
                0_i32,
                -1_714_i32,
                -4_286_i32,
                -6_000_i32,
                -8_400_i32,
                -12_000_i32
            ]
        );
    }

    #[test]
    fn ffmpeg_report_preserves_measurements_and_uses_one_point_per_second() {
        let report = "[Parsed_ebur128_1 @ 0] t: 0.89998 TARGET:-23 LUFS M: -35.7 S: -120.7 I: -35.7 LUFS LRA: 0.0 LU\n\
            [Parsed_ebur128_1 @ 0] t: 0.99998 TARGET:-23 LUFS M: -35.7 S: -120.7 I: -35.7 LUFS LRA: 0.0 LU\n\
            [Parsed_ebur128_1 @ 0] t: 1.99998 TARGET:-23 LUFS M: -35.7 S: -35.7 I: -35.7 LUFS LRA: 0.0 LU\n\
            [Parsed_ebur128_1 @ 0] Summary:\n\
            Integrated loudness:\n I: -19.4 LUFS\n Threshold: -30.0 LUFS\n Loudness range:\n LRA: 12.3 LU\n True peak:\n Peak: -1.2 dBFS\n";
        let analysis = parse(report).expect("valid report");
        assert_eq!(analysis.integrated_tenths, -194_i32);
        assert_eq!(analysis.range_tenths, 123_i32);
        assert_eq!(analysis.peak_tenths, Some(-12_i32));
        assert_eq!(analysis.gains, vec![3_000_i32, 3_000_i32]);
        assert!(parse("no audio").is_err());
    }
}

#[cfg(test)]
#[test]
fn custom_envelope_uses_cached_levels_and_respects_new_limits() {
    let levels = [-600_i32, -350_i32, -20_i32];
    let settings = NormalizationSettings {
        target: -240,
        boost: 120,
        reduction: 240,
        quiet: -500,
        peak: -10,
        smoothing: 1,
    };
    assert_eq!(
        envelope(&levels, settings),
        vec![0_i32, 11_000_i32, -22_000_i32]
    );
    assert_eq!(
        envelope(&levels, NormalizationSettings::default()),
        smooth(&levels)
    );
}
