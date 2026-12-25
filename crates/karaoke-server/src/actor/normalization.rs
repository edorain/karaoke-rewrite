use std::{collections::BTreeMap, sync::Arc};

use karaoke_core::{NormalizationParameter, NormalizationSettings, PlayToken, Revision, SongId};
use karaoke_protocol::{
    ServerMessage, VERSION, WireAudioMode, WireLoudness, WireRejection, WireRole,
};
use tokio::sync::{mpsc, watch};

use super::{LoudnessMessage, Session};
use crate::{
    loudness_worker::{Analysis, Job, RawAnalysis},
    player_worker::{
        normalization::{Plan, Selection},
        remembered::SourceVersion,
    },
};

type Levels = BTreeMap<(SongId, WireAudioMode), Arc<Vec<i32>>>;
type Results = BTreeMap<(SongId, WireAudioMode), Record>;

struct Record {
    revision: Revision,
    analysis: Option<Arc<Analysis>>,
}

struct Running {
    job: Job,
    invalidated: bool,
}

#[derive(Default)]
pub(super) struct Normalization {
    pub(super) worker: Option<mpsc::Sender<Job>>,
    pub(super) player: Option<watch::Sender<Plan>>,
    pub(super) settings: NormalizationSettings,
    pub(super) persistence: Option<watch::Sender<NormalizationSettings>>,
    settings_revision: u64,
    bypassed: bool,
    active: bool,
    running: Option<Running>,
    results: Results,
    levels: Levels,
}

impl Session {
    pub(super) fn loudness_message(&mut self, message: LoudnessMessage) {
        match message {
            LoudnessMessage::Analyzed(job, result) => self.raw_loudness_finished(&job, result),
            LoudnessMessage::Applied(token, mode, active, revision) => {
                if revision == self.normalization.settings_revision {
                    self.normalization_finished(token, mode, active);
                }
            }
            LoudnessMessage::SourceMismatch(token, mode, expected, source_changed) => {
                self.refresh_loudness(token, mode, expected, source_changed);
            }
        }
    }

    fn refresh_loudness(
        &mut self,
        token: PlayToken,
        mode: WireAudioMode,
        expected: (SourceVersion, SourceVersion),
        source_changed: bool,
    ) {
        let Some(current) = self
            .state
            .current()
            .filter(|current| current.play_token == token && self.audio.mode() == mode)
        else {
            return;
        };
        let key = (current.entry.song.clone(), mode);
        if self
            .normalization
            .results
            .get(&key)
            .and_then(|record| record.analysis.as_ref())
            .is_some_and(|analysis| (analysis.source, analysis.audio) == expected)
        {
            self.normalization.results.remove(&key);
            self.normalization.levels.remove(&key);
            if source_changed {
                let other = match mode {
                    WireAudioMode::Original => WireAudioMode::Instrumental,
                    WireAudioMode::Instrumental => WireAudioMode::Original,
                };
                self.normalization.results.remove(&(key.0.clone(), other));
                self.normalization.levels.remove(&(key.0.clone(), other));
            }
            if let Some(running) = self.normalization.running.as_mut().filter(|running| {
                running.job.song == key.0 && (source_changed || running.job.mode == mode)
            }) {
                running.invalidated = true;
            }
            if let Some(frame) = self.loudness_snapshot() {
                self.broadcast_host(&frame);
            }
            tracing::debug!(
                play_token = token.get(),
                song_id = key.0.as_str(),
                ?mode,
                "rechecking mismatched loudness source"
            );
            self.update_normalization();
            self.schedule_loudness();
        }
    }

    pub(super) fn normalization_snapshot(&self) -> Option<ServerMessage> {
        self.normalization.player.as_ref()?;
        Some(ServerMessage::Normalization {
            protocol_version: VERSION,
            enabled: !self.normalization.bypassed,
            play_token: self.state.current().map(|current| current.play_token.get()),
            active: self.normalization.active,
        })
    }

    pub(super) fn normalization_settings_snapshot(&self) -> Option<ServerMessage> {
        self.normalization.player.as_ref()?;
        Some(ServerMessage::NormalizationSettings {
            protocol_version: VERSION,
            settings: self.normalization.settings,
        })
    }

    pub(super) fn change_normalization(
        &mut self,
        parameter: NormalizationParameter,
        value: i32,
    ) -> Result<(), WireRejection> {
        let settings = self
            .normalization
            .settings
            .changed(parameter, value)
            .ok_or(WireRejection::InvalidCommand)?;
        self.save_normalization(settings)
    }

    pub(super) fn save_normalization(
        &mut self,
        settings: NormalizationSettings,
    ) -> Result<(), WireRejection> {
        if self.normalization.player.is_none() {
            return Err(WireRejection::InvalidPlaybackState);
        }
        if settings != self.normalization.settings {
            self.normalization.settings_revision = self
                .normalization
                .settings_revision
                .checked_add(1)
                .ok_or(WireRejection::Internal)?;
            self.normalization.settings = settings;
            self.normalization.active = false;
            if let Some(sender) = &self.normalization.persistence {
                sender.send_replace(settings);
            }
            self.update_normalization();
            self.publish_normalization();
            tracing::debug!(?settings, "normalization settings changed");
        }
        if let Some(frame) = self.normalization_settings_snapshot() {
            self.broadcast_host(&frame);
        }
        Ok(())
    }

    pub(super) fn loudness_snapshot(&self) -> Option<ServerMessage> {
        self.normalization.worker.as_ref()?;
        let mut original = BTreeMap::new();
        let mut instrumental = BTreeMap::new();
        for ((song, mode), result) in &self.normalization.results {
            if self.state.catalog_revision() != Some(result.revision) || !self.state.has_song(song)
            {
                continue;
            }
            let map = match mode {
                WireAudioMode::Original => &mut original,
                WireAudioMode::Instrumental => &mut instrumental,
            };
            map.insert(song.as_str().to_owned(), status(result.analysis.as_deref()));
        }
        if let Some(job) = self
            .normalization
            .running
            .as_ref()
            .filter(|running| {
                !running.invalidated && self.state.catalog_revision() == Some(running.job.revision)
            })
            .map(|running| &running.job)
        {
            let map = match job.mode {
                WireAudioMode::Original => &mut original,
                WireAudioMode::Instrumental => &mut instrumental,
            };
            map.insert(job.song.as_str().to_owned(), WireLoudness::Analyzing);
        }
        Some(ServerMessage::LoudnessCatalog {
            protocol_version: VERSION,
            original,
            instrumental,
        })
    }

    pub(super) fn set_normalization(&mut self, enabled: bool) -> Result<(), WireRejection> {
        if self.normalization.player.is_none() {
            return Err(WireRejection::InvalidPlaybackState);
        }
        if self.normalization.bypassed == enabled {
            self.normalization.settings_revision = self
                .normalization
                .settings_revision
                .checked_add(1)
                .ok_or(WireRejection::Internal)?;
            self.normalization.bypassed = !enabled;
            self.normalization.active = false;
        }
        self.update_normalization();
        self.publish_normalization();
        Ok(())
    }

    pub(super) fn update_normalization(&self) {
        let Some(player) = &self.normalization.player else {
            return;
        };
        let selection = self.state.current().map(|current| {
            let analysis = |mode| {
                if self.normalization.bypassed {
                    None
                } else {
                    self.normalization
                        .results
                        .get(&(current.entry.song.clone(), mode))
                        .and_then(|record| {
                            let analysis = record.analysis.as_ref()?;
                            let Some(levels) = self
                                .normalization
                                .levels
                                .get(&(current.entry.song.clone(), mode))
                            else {
                                return Some(Arc::clone(analysis));
                            };
                            let mut measurements = (*analysis.measurements).clone();
                            measurements.gains =
                                karaoke_jobs::envelope(levels, self.normalization.settings);
                            Some(Arc::new(Analysis {
                                source: analysis.source,
                                audio: analysis.audio,
                                measurements: Arc::new(measurements),
                            }))
                        })
                }
            };
            Selection {
                token: current.play_token,
                settings: self.normalization.settings,
                settings_revision: self.normalization.settings_revision,
                original: analysis(WireAudioMode::Original),
                instrumental: analysis(WireAudioMode::Instrumental),
            }
        });
        let plan = Plan { selection };
        player.send_if_modified(|previous| {
            if *previous == plan {
                return false;
            }
            *previous = plan;
            true
        });
    }

    pub(super) fn reset_normalization(&mut self) {
        self.normalization.active = false;
        self.normalization.results.retain(|(song, _), _| {
            self.state.has_song(song)
                || self
                    .state
                    .current()
                    .is_some_and(|current| &current.entry.song == song)
        });
        self.normalization
            .levels
            .retain(|key, _| self.normalization.results.contains_key(key));
        self.publish_normalization();
    }

    pub(super) fn normalization_finished(
        &mut self,
        token: PlayToken,
        mode: WireAudioMode,
        active: bool,
    ) {
        if self
            .state
            .current()
            .is_some_and(|current| current.play_token == token)
            && self.audio.mode() == mode
        {
            self.normalization.active = active;
            tracing::debug!(
                play_token = token.get(),
                ?mode,
                active,
                "leveling update confirmed"
            );
            self.publish_normalization();
        }
    }

    pub(super) fn reconcile_loudness(&mut self) {
        self.normalization.results.retain(|(song, _), _| {
            self.state.has_song(song)
                || self
                    .state
                    .current()
                    .is_some_and(|current| &current.entry.song == song)
        });
        self.normalization
            .levels
            .retain(|key, _| self.normalization.results.contains_key(key));
        if let Some(frame) = self.loudness_snapshot() {
            self.broadcast_host(&frame);
        }
        self.update_normalization();
        self.schedule_loudness();
    }

    pub(super) fn schedule_loudness(&mut self) {
        let Some(worker) = &self.normalization.worker else {
            return;
        };
        if self.normalization.running.is_some() {
            return;
        }
        let Some(revision) = self.state.catalog_revision() else {
            return;
        };
        let priorities = self
            .state
            .current()
            .map(|current| &current.entry.song)
            .into_iter()
            .chain(
                self.state
                    .pending()
                    .iter()
                    .filter_map(|entry| entry.song.as_ref()),
            )
            .chain(self.library.song_ids());
        let next = priorities
            .filter(|song| self.state.has_song(song))
            .find_map(|song| {
                [WireAudioMode::Original, WireAudioMode::Instrumental]
                    .into_iter()
                    .find(|&mode| {
                        (mode == WireAudioMode::Original || self.instrumentals.ready(song))
                            && self
                                .normalization
                                .results
                                .get(&(song.clone(), mode))
                                .is_none_or(|record| record.revision != revision)
                    })
                    .map(|mode| Job {
                        song: song.clone(),
                        mode,
                        revision,
                    })
            });
        let Some(job) = next else { return };
        if let Err(error) = worker.try_send(job.clone()) {
            tracing::warn!(%error, song_id = job.song.as_str(), "loudness dispatch failed");
            return;
        }
        tracing::debug!(song_id = job.song.as_str(), mode = ?job.mode, revision = job.revision.get(), "loudness job dispatched");
        self.normalization.running = Some(Running {
            job: job.clone(),
            invalidated: false,
        });
        self.publish_loudness_change(&job, WireLoudness::Analyzing);
    }

    #[cfg(test)]
    fn loudness_finished(&mut self, job: &Job, result: Option<Analysis>) {
        self.finish_analysis(job, result, None);
    }

    fn raw_loudness_finished(&mut self, job: &Job, result: Option<RawAnalysis>) {
        let (analysis, levels) = result.map_or((None, None), |(analysis, levels)| {
            (Some(analysis), Some(levels))
        });
        self.finish_analysis(job, analysis, levels);
    }

    fn finish_analysis(
        &mut self,
        job: &Job,
        result: Option<Analysis>,
        levels: Option<Arc<Vec<i32>>>,
    ) {
        let Some(running) = self
            .normalization
            .running
            .as_ref()
            .filter(|running| &running.job == job)
        else {
            return;
        };
        let valid = !running.invalidated;
        self.normalization.running = None;
        if valid
            && self.state.catalog_revision() == Some(job.revision)
            && self.state.has_song(&job.song)
        {
            let wire = status(result.as_ref());
            self.normalization.results.insert(
                (job.song.clone(), job.mode),
                Record {
                    revision: job.revision,
                    analysis: result.map(Arc::new),
                },
            );
            let key = (job.song.clone(), job.mode);
            if let Some(levels) = levels {
                self.normalization.levels.insert(key, levels);
            } else {
                self.normalization.levels.remove(&key);
            }
            self.publish_loudness_change(job, wire);
            self.update_normalization();
            self.publish_waveforms(&job.song);
        }
        self.schedule_loudness();
    }

    /// The measured outline of one audio variant from the current catalog.
    pub(super) fn measured_waveform(&self, song: &SongId, mode: WireAudioMode) -> Option<Vec<u8>> {
        let revision = self.state.catalog_revision()?;
        let peaks = &self
            .normalization
            .results
            .get(&(song.clone(), mode))
            .filter(|record| record.revision == revision)?
            .analysis
            .as_ref()?
            .measurements
            .waveform;
        (!peaks.is_empty()).then(|| peaks.clone())
    }

    fn publish_loudness_change(&mut self, job: &Job, analysis: WireLoudness) {
        self.broadcast_host(&ServerMessage::LoudnessChanged {
            protocol_version: VERSION,
            song_id: job.song.as_str().to_owned(),
            mode: job.mode,
            analysis,
        });
    }

    fn publish_normalization(&mut self) {
        if let Some(frame) = self.normalization_snapshot() {
            self.broadcast_host(&frame);
        }
    }

    fn broadcast_host(&mut self, frame: &ServerMessage) {
        let dropped: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, client)| {
                client.role == WireRole::Host && client.outbound.try_send(frame.clone()).is_err()
            })
            .map(|(&id, _)| id)
            .collect();
        for id in dropped {
            self.disconnect(id);
        }
    }
}

fn status(result: Option<&Analysis>) -> WireLoudness {
    result.map_or(WireLoudness::Failed, |analysis| WireLoudness::Ready {
        integrated_tenths: analysis.measurements.integrated_tenths,
        peak_tenths: analysis.measurements.peak_tenths,
        range_tenths: analysis.measurements.range_tenths,
    })
}

#[cfg(test)]
mod tests;
