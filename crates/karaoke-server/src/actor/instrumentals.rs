use std::collections::BTreeMap;

use karaoke_core::SongId;
use karaoke_protocol::{ServerMessage, VERSION, WireInstrumentalStatus};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::Session;
use crate::separator_worker::Preparation;

#[derive(Default)]
pub(super) struct Instrumentals {
    worker: Option<mpsc::Sender<SongId>>,
    running: Option<Running>,
    statuses: BTreeMap<SongId, WireInstrumentalStatus>,
}

struct Running {
    song: SongId,
    removed: bool,
}

impl Instrumentals {
    pub(super) fn ready(&self, song: &SongId) -> bool {
        self.statuses.get(song) == Some(&WireInstrumentalStatus::Ready)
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

    pub(super) fn schedule_instrumental(&mut self) {
        let Some(worker) = &self.instrumentals.worker else {
            return;
        };
        if self.instrumentals.running.is_some() {
            return;
        }
        // Derive priority from the latest state every time the slot opens.
        let next = self
            .state
            .current()
            .map(|current| &current.entry)
            .into_iter()
            .chain(self.state.pending())
            .map(|entry| &entry.song)
            .find(|song| {
                self.state.has_song(song) && !self.instrumentals.statuses.contains_key(song)
            });
        let Some(song) = next.cloned() else { return };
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
            let status = match outcome {
                Preparation::Ready => WireInstrumentalStatus::Ready,
                Preparation::Failed => WireInstrumentalStatus::Failed,
            };
            self.set_instrumental_status(song, status);
        }
        self.schedule_instrumental();
    }

    pub(super) fn reconcile_instrumentals(&mut self) {
        if let Some(job) = &mut self.instrumentals.running
            && !self.state.has_song(&job.song)
        {
            job.removed = true;
        }
        let previous_count = self.instrumentals.statuses.len();
        self.instrumentals
            .statuses
            .retain(|song, _| self.state.has_song(song));
        if previous_count != self.instrumentals.statuses.len()
            && let Some(frame) = self.instrumentals.snapshot()
        {
            self.broadcast_instrumental(&frame);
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
        self.broadcast_instrumental(&frame);
    }

    pub(super) fn broadcast_instrumental(&mut self, frame: &ServerMessage) {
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
