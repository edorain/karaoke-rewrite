//! Bounded background analysis of original and prepared instrumental audio.

use std::{collections::BTreeMap, fs::File, io, sync::Arc};

use karaoke_core::{Revision, SongId};
use karaoke_jobs::{Loudness, LoudnessFormat, Separator, analyze_loudness_raw};
use karaoke_library::FileMediaStore;
use karaoke_protocol::WireAudioMode;
use tokio::{sync::mpsc, task::JoinSet};
use tokio_util::sync::CancellationToken;

use crate::{
    actor::{LoudnessMessage, Message},
    player_worker::remembered::SourceVersion,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Job {
    pub(crate) song: SongId,
    pub(crate) mode: WireAudioMode,
    pub(crate) revision: Revision,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Analysis {
    pub(crate) source: SourceVersion,
    pub(crate) audio: SourceVersion,
    pub(crate) measurements: Arc<Loudness>,
}

pub(crate) fn start(
    workers: &mut JoinSet<io::Result<()>>,
    store: FileMediaStore,
    separator: Option<Arc<Separator>>,
    actor: mpsc::Sender<Message>,
    shutdown: CancellationToken,
) -> mpsc::Sender<Job> {
    let (sender, mut jobs) = mpsc::channel(1);
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        let mut cache = BTreeMap::new();
        while let Some(job) = runtime.block_on(async {
            tokio::select! {
                () = shutdown.cancelled() => None,
                job = jobs.recv() => job,
            }
        }) {
            let result = measure((&store, separator.as_deref()), &job, &mut cache, &shutdown, &runtime);
            if let Err(error) = &result {
                tracing::warn!(song_id = job.song.as_str(), mode = ?job.mode, %error, "loudness analysis failed");
            }
            if actor.blocking_send(Message::Loudness(LoudnessMessage::Analyzed(job, result.ok()))).is_err() {
                break;
            }
        }
        Ok(())
    });
    sender
}

pub(crate) type RawAnalysis = (Analysis, Arc<Vec<i32>>);
type Cache = BTreeMap<(SourceVersion, SourceVersion), (Arc<Loudness>, Arc<Vec<i32>>)>;

fn measure(
    (store, separator): (&FileMediaStore, Option<&Separator>),
    job: &Job,
    cache: &mut Cache,
    shutdown: &CancellationToken,
    runtime: &tokio::runtime::Handle,
) -> io::Result<RawAnalysis> {
    let media = store.open_song(&job.song)?;
    let metadata = media.metadata()?;
    let source = SourceVersion::from(&metadata);
    let (audio, format) = match job.mode {
        WireAudioMode::Original => (media.try_clone()?, LoudnessFormat::Mp4),
        WireAudioMode::Instrumental => {
            let separator = separator.ok_or(io::ErrorKind::NotFound)?;
            (
                File::open(separator.prepared_path(&metadata))?,
                LoudnessFormat::Flac,
            )
        }
    };
    let version = SourceVersion::from(&audio.metadata()?);
    let key = (source, version);
    let (measurements, levels) = if let Some(cached) = cache.get(&key) {
        tracing::debug!(song_id = job.song.as_str(), mode = ?job.mode, "reusing cached loudness analysis");
        cached.clone()
    } else {
        let result =
            runtime.block_on(analyze_loudness_raw(audio.try_clone()?, format, shutdown))?;
        if SourceVersion::from(&audio.metadata()?) != version
            || SourceVersion::from(&media.metadata()?) != source
            || SourceVersion::from(&store.open_song(&job.song)?.metadata()?) != source
        {
            return Err(io::Error::other("audio source changed during analysis"));
        }
        let result = (Arc::new(result.0), Arc::new(result.1));
        // Bound retained versions; the session retains current catalog results.
        if cache.len() >= 512 {
            cache.pop_first();
        }
        cache.insert(key, result.clone());
        result
    };
    tracing::debug!(song_id = job.song.as_str(), mode = ?job.mode, integrated_tenths = measurements.integrated_tenths, peak_tenths = ?measurements.peak_tenths, range_tenths = measurements.range_tenths, "loudness analysis ready");
    Ok((
        Analysis {
            source,
            audio: version,
            measurements,
        },
        levels,
    ))
}
