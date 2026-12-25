use std::collections::{BTreeMap, VecDeque};

use karaoke_core::SongId;
use karaoke_protocol::{ServerMessage, VERSION, WireInstrumentalStatus};
use tokio::sync::{mpsc, watch};
use tracing::{debug, warn};

use super::Session;
use crate::separator_worker::{CatalogUpdate, Preparation, Reconciled};

#[derive(Default)]
pub(super) struct Instrumentals {
    worker: Option<mpsc::Sender<SongId>>,
    running: Option<Running>,
    statuses: BTreeMap<SongId, WireInstrumentalStatus>,
    background: Option<Background>,
}

struct Background {
    catalog: watch::Sender<Option<CatalogUpdate>>,
    remaining: VecDeque<SongId>,
    available: bool,
    retry: u64,
}

struct Running {
    song: SongId,
    removed: bool,
}

impl Instrumentals {
    pub(super) fn ready(&self, song: &SongId) -> bool {
        self.statuses.get(song) == Some(&WireInstrumentalStatus::Ready)
    }

    pub(super) const fn configured(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn status(&self, song: &SongId) -> Option<WireInstrumentalStatus> {
        self.statuses.get(song).copied()
    }

    pub(super) fn snapshot(&self) -> Option<ServerMessage> {
        self.worker.as_ref()?;
        Some(ServerMessage::Instrumentals {
            protocol_version: VERSION,
            songs: self
                .statuses
                .iter()
                .map(|(song, &status)| (song.as_str().to_owned(), status))
                .collect(),
        })
    }
}

impl Session {
    pub(super) fn configure_separator(&mut self, worker: mpsc::Sender<SongId>) {
        self.instrumentals.worker = Some(worker);
    }

    pub(super) fn enable_background_preparation(
        &mut self,
        catalog: watch::Sender<Option<CatalogUpdate>>,
    ) {
        self.instrumentals.background = Some(Background {
            catalog,
            remaining: VecDeque::new(),
            available: false,
            retry: 0,
        });
    }

    pub(super) const fn retry_instrumentals_on_scan(&mut self) {
        if let Some(background) = &mut self.instrumentals.background {
            background.retry = background.retry.saturating_add(1);
        }
    }

    pub(super) fn instrumentals_reconciled(&mut self, result: Reconciled) {
        if self.state.catalog_revision() != Some(result.revision) {
            return;
        }
        let Some(background) = &mut self.instrumentals.background else {
            return;
        };
        self.instrumentals.statuses = result
            .ready
            .into_iter()
            .map(|song| (song, WireInstrumentalStatus::Ready))
            .chain(
                result
                    .failed
                    .into_iter()
                    .map(|song| (song, WireInstrumentalStatus::Failed)),
            )
            .collect();
        background.available = result.available;
        self.broadcast_instrumental_snapshot();
        self.switch_to_preferred_audio();
        self.schedule_instrumental();
        self.schedule_loudness();
    }

    pub(super) fn schedule_instrumental(&mut self) {
        let Some(worker) = &self.instrumentals.worker else {
            return;
        };
        if self.instrumentals.running.is_some()
            || self
                .instrumentals
                .background
                .as_ref()
                .is_some_and(|background| !background.available)
        {
            return;
        }
        // Derive priority from the latest state every time the slot opens.
        let next = self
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
            .find(|song| {
                self.state.has_song(song) && !self.instrumentals.statuses.contains_key(song)
            });
        let next = next.cloned().or_else(|| {
            let remaining = &mut self.instrumentals.background.as_mut()?.remaining;
            let statuses = &self.instrumentals.statuses;
            remaining
                .iter()
                .find(|song| !statuses.contains_key(*song))
                .cloned()
        });
        let Some(song) = next else { return };
        if let Err(error) = worker.try_send(song.clone()) {
            warn!(song_id = song.as_str(), %error, "separator dispatch failed");
            return;
        }
        self.instrumentals.running = Some(Running {
            song: song.clone(),
            removed: false,
        });
        self.set_instrumental_status(song, WireInstrumentalStatus::Preparing);
    }

    pub(super) fn instrumental_finished(&mut self, song: SongId, outcome: Preparation) {
        let Some(running) = self
            .instrumentals
            .running
            .as_ref()
            .filter(|job| job.song == song)
        else {
            warn!(song_id = song.as_str(), "unexpected separator result");
            return;
        };
        let publish = !running.removed;
        self.instrumentals.running = None;
        if publish {
            match outcome {
                Preparation::Ready => {
                    self.set_instrumental_status(song, WireInstrumentalStatus::Ready);
                }
                Preparation::Failed => {
                    self.set_instrumental_status(song, WireInstrumentalStatus::Failed);
                }
                Preparation::WaitingForSpace => {
                    if let Some(background) = &mut self.instrumentals.background {
                        background.available = false;
                    }
                    self.instrumentals.statuses.remove(&song);
                    self.broadcast_instrumental_snapshot();
                }
            }
            if let Some(background) = &mut self.instrumentals.background {
                let statuses = &self.instrumentals.statuses;
                while background
                    .remaining
                    .front()
                    .is_some_and(|song| statuses.contains_key(song))
                {
                    background.remaining.pop_front();
                }
            }
        }
        self.schedule_instrumental();
        self.schedule_loudness();
    }

    pub(super) fn reconcile_instrumentals(&mut self) {
        if let Some(job) = &mut self.instrumentals.running
            && !self.state.has_song(&job.song)
        {
            job.removed = true;
        }
        if let Some(background) = &mut self.instrumentals.background
            && let Some(revision) = self.state.catalog_revision()
        {
            let songs: Vec<_> = self.library.song_ids().cloned().collect();
            background.remaining = songs.iter().cloned().collect();
            background.available = false;
            background.catalog.send_replace(Some(CatalogUpdate {
                revision,
                songs: std::sync::Arc::from(songs),
                retry: background.retry,
            }));
            if let Some(job) = &mut self.instrumentals.running {
                job.removed = true;
            }
            self.instrumentals.statuses.clear();
            self.broadcast_instrumental_snapshot();
            return;
        }
        let previous_count = self.instrumentals.statuses.len();
        self.instrumentals
            .statuses
            .retain(|song, _| self.state.has_song(song));
        if previous_count != self.instrumentals.statuses.len() {
            self.broadcast_instrumental_snapshot();
        }
    }

    fn broadcast_instrumental_snapshot(&mut self) {
        if let Some(frame) = self.instrumentals.snapshot() {
            self.broadcast_feature(&frame);
        }
    }

    fn set_instrumental_status(&mut self, song: SongId, status: WireInstrumentalStatus) {
        debug!(
            song_id = song.as_str(),
            ?status,
            revision = self.state.revision().get(),
            "instrumental status changed"
        );
        let frame = ServerMessage::InstrumentalChanged {
            protocol_version: VERSION,
            song_id: song.as_str().to_owned(),
            status,
        };
        self.instrumentals.statuses.insert(song, status);
        self.broadcast_feature(&frame);
        if status == WireInstrumentalStatus::Ready {
            self.switch_to_preferred_audio();
        }
    }

    pub(super) fn broadcast_feature(&mut self, frame: &ServerMessage) {
        let dropped: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, client)| client.outbound.try_send(frame.clone()).is_err())
            .map(|(&id, _)| id)
            .collect();
        for id in dropped {
            self.disconnect(id);
        }
    }
}
