use karaoke_core::{PitchTempoChange, PlayToken, Semitones, Tempo};
use karaoke_protocol::{ServerMessage, VERSION, WireRejection};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{ConnectionId, Session};
use crate::player_worker::TuningRequest;

#[derive(Default)]
pub(super) struct Tuning {
    pub(super) worker: Option<mpsc::Sender<TuningRequest>>,
    pitch: Semitones,
    tempo: Tempo,
    pending: Option<TuningRequest>,
}

impl Session {
    pub(super) fn tuning_snapshot(&self) -> Option<ServerMessage> {
        self.tuning.worker.as_ref()?;
        Some(ServerMessage::PitchTempo {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            semitones: self.tuning.pitch.get(),
            tempo_percent: self.tuning.tempo.get(),
            changing: self.tuning.pending.is_some(),
        })
    }

    pub(super) const fn reset_tuning(&mut self) {
        self.tuning.pitch = Semitones::NEUTRAL;
        self.tuning.tempo = Tempo::NORMAL;
        self.tuning.pending = None;
    }

    pub(super) fn request_tuning(
        &mut self,
        connection: ConnectionId,
        token: PlayToken,
        change: PitchTempoChange,
    ) -> Result<(), WireRejection> {
        let worker = self
            .tuning
            .worker
            .as_ref()
            .ok_or(WireRejection::InvalidPlaybackState)?;
        if self.tuning.pending.is_some() {
            return Err(WireRejection::Busy);
        }
        let previous = match change {
            PitchTempoChange::Pitch(_) => PitchTempoChange::Pitch(self.tuning.pitch),
            PitchTempoChange::Tempo(_) => PitchTempoChange::Tempo(self.tuning.tempo),
        };
        if previous == change {
            return Ok(());
        }
        let request = TuningRequest {
            connection,
            token,
            change,
            previous,
        };
        worker.try_send(request).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
            mpsc::error::TrySendError::Closed(_) => WireRejection::InvalidPlaybackState,
        })?;
        self.tuning.pending = Some(request);
        self.publish_tuning();
        Ok(())
    }

    pub(super) fn tuning_finished(&mut self, request: TuningRequest, success: bool) {
        if self.tuning.pending != Some(request)
            || self
                .state
                .current()
                .is_none_or(|current| current.play_token != request.token)
        {
            debug!(
                play_token = request.token.get(),
                "discarding stale tuning result"
            );
            return;
        }
        self.tuning.pending = None;
        if success {
            match request.change {
                PitchTempoChange::Pitch(pitch) => self.tuning.pitch = pitch,
                PitchTempoChange::Tempo(tempo) => self.tuning.tempo = tempo,
            }
        }
        debug!(play_token = request.token.get(), ?request.change, success, "tuning request finished");
        self.publish_tuning();
        if !success
            && self
                .connections
                .get(&request.connection)
                .is_some_and(|client| {
                    client
                        .outbound
                        .try_send(ServerMessage::PitchTempoFailed {
                            protocol_version: VERSION,
                            play_token: request.token.get(),
                        })
                        .is_err()
                })
        {
            warn!(
                play_token = request.token.get(),
                "tuning failure notice could not be delivered"
            );
            self.disconnect(request.connection);
        }
    }

    pub(super) fn publish_tuning(&mut self) {
        if let Some(frame) = self.tuning_snapshot() {
            self.broadcast_feature(&frame);
        }
    }
}
