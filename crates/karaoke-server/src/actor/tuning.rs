use std::collections::BTreeMap;

use karaoke_core::{
    PitchTempoChange, PlayToken, Playback, PracticeLoop, Semitones, SongId, Tempo, VideoOffset,
};
use karaoke_protocol::{ServerMessage, VERSION, WireLoop, WireRejection};
use tokio::sync::mpsc;
use tracing::{debug, warn};

use super::{ConnectionId, Session};
use crate::player_worker::{
    TuningRequest,
    remembered::{
        Settings, SourceVersion,
        persistence::{Offsets, Persistence},
    },
};

#[derive(Default)]
pub(super) struct Tuning {
    pub(super) worker: Option<mpsc::Sender<TuningRequest>>,
    pitch: Semitones,
    tempo: Tempo,
    video_offset: VideoOffset,
    practice_loop: Option<PracticeLoop>,
    pub(super) pending: Option<TuningRequest>,
    pub(super) source: Option<SourceVersion>,
    remembered: BTreeMap<SongId, (SourceVersion, Settings)>,
    persistence: Option<tokio::sync::watch::Sender<Offsets>>,
}

impl Tuning {
    pub(super) fn configure_persistence(&mut self, (offsets, worker): Persistence) {
        self.remembered
            .extend(offsets.into_iter().map(|(song, (source, video_offset))| {
                (
                    song,
                    (
                        source,
                        Settings {
                            video_offset,
                            ..Settings::default()
                        },
                    ),
                )
            }));
        self.persistence = Some(worker);
    }

    fn persist(&self) {
        if let Some(worker) = &self.persistence {
            let offsets = self
                .remembered
                .iter()
                .filter(|(_, (_, settings))| settings.video_offset != VideoOffset::NEUTRAL)
                .map(|(song, (source, settings))| (song.clone(), (*source, settings.video_offset)))
                .collect::<Offsets>();
            worker.send_if_modified(|previous| {
                if *previous == offsets {
                    return false;
                }
                *previous = offsets;
                true
            });
        }
    }
}

impl Session {
    pub(super) fn tuning_snapshot(&self) -> Option<ServerMessage> {
        self.tuning.worker.as_ref()?;
        Some(ServerMessage::PitchTempo {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            semitones: self.tuning.pitch.get(),
            tempo_percent: self.tuning.tempo.get(),
            video_offset_ms: self.tuning.video_offset.get(),
            changing: self.tuning.pending.is_some(),
        })
    }

    pub(super) fn practice_loop_snapshot(&self) -> Option<ServerMessage> {
        self.tuning.worker.as_ref()?;
        let changing = self
            .tuning
            .pending
            .is_some_and(|request| matches!(request.change, PitchTempoChange::Loop(_)));
        Some(ServerMessage::PracticeLoop {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            range: self.tuning.practice_loop.map(|range| WireLoop {
                start_ms: range.start_ms(),
                end_ms: range.end_ms(),
            }),
            changing,
        })
    }

    pub(super) fn reset_tuning(&mut self) {
        self.tuning.pitch = Semitones::NEUTRAL;
        self.tuning.tempo = Tempo::NORMAL;
        self.tuning.video_offset = VideoOffset::NEUTRAL;
        self.tuning.practice_loop = None;
        self.tuning.pending = None;
        self.tuning.source = None;
        self.subtitles.reset();
    }

    pub(super) fn source_reply(
        &mut self,
        token: PlayToken,
        source: Option<SourceVersion>,
        reply: tokio::sync::oneshot::Sender<Settings>,
    ) {
        if reply.send(self.source_tuning(token, source)).is_err() {
            debug!(
                play_token = token.get(),
                "tuning source requester disconnected"
            );
        }
    }

    pub(super) fn source_tuning(
        &mut self,
        token: PlayToken,
        source: Option<SourceVersion>,
    ) -> Settings {
        let Playback::Loading(current) = self.state.playback() else {
            return Settings::default();
        };
        if current.play_token != token {
            return Settings::default();
        }
        self.tuning.source = source;
        let song = &current.entry.song;
        if let Some(&(version, settings)) = self.tuning.remembered.get(song) {
            if Some(version) == source {
                return settings;
            }
            self.tuning.remembered.remove(song);
            self.tuning.persist();
            debug!(
                song_id = song.as_str(),
                play_token = token.get(),
                "discarding tuning for replaced source"
            );
        }
        Settings::default()
    }

    pub(super) fn started_tuning(&mut self, token: PlayToken, settings: Settings) {
        if matches!(self.state.playback(), Playback::Loading(current) if current.play_token == token)
        {
            self.tuning.pitch = settings.pitch;
            self.tuning.tempo = settings.tempo;
            self.tuning.video_offset = settings.video_offset;
            self.remember_tuning();
            self.publish_tuning();
        }
    }

    pub(super) fn migrate_tuning(&mut self, previous: &SongId, next: Option<&SongId>) {
        if let Some(saved) = self.tuning.remembered.remove(previous)
            && let Some(next) = next
        {
            self.tuning.remembered.insert(next.clone(), saved);
        }
        self.tuning.persist();
    }

    pub(super) fn prune_tuning(&mut self) {
        self.prune_subtitles();
        self.tuning
            .remembered
            .retain(|song, _| self.state.has_song(song));
        self.tuning.persist();
        if self
            .state
            .current()
            .is_some_and(|current| !self.state.has_song(&current.entry.song))
        {
            self.tuning.source = None;
        }
    }

    fn remember_tuning(&mut self) {
        if let Some(source) = self.tuning.source
            && let Some(current) = self.state.current()
            && self.state.has_song(&current.entry.song)
        {
            let settings = Settings {
                pitch: self.tuning.pitch,
                tempo: self.tuning.tempo,
                video_offset: self.tuning.video_offset,
            };
            if settings == Settings::default() {
                self.tuning.remembered.remove(&current.entry.song);
            } else {
                self.tuning
                    .remembered
                    .insert(current.entry.song.clone(), (source, settings));
            }
            self.tuning.persist();
        }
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
        if self.tuning.pending.is_some() || self.lyrics.installing.is_some() {
            return Err(WireRejection::Busy);
        }
        let previous = match change {
            PitchTempoChange::Subtitle(choice) => {
                PitchTempoChange::Subtitle(self.subtitles.previous(choice)?)
            }
            PitchTempoChange::LyricOffset(choice, _) => {
                if choice.get() == 0 || choice != self.subtitles.selected {
                    return Err(WireRejection::InvalidCommand);
                }
                PitchTempoChange::LyricOffset(choice, self.subtitles.offset)
            }
            PitchTempoChange::Pitch(_) => PitchTempoChange::Pitch(self.tuning.pitch),
            PitchTempoChange::Tempo(_) => PitchTempoChange::Tempo(self.tuning.tempo),
            PitchTempoChange::VideoOffset(_) => {
                PitchTempoChange::VideoOffset(self.tuning.video_offset)
            }
            PitchTempoChange::Loop(range) => {
                if let Some(range) = range {
                    let duration_ms = self
                        .seek_duration_ms(token)
                        .ok_or(WireRejection::InvalidPlaybackState)?;
                    if u64::from(range.end_ms()) > duration_ms {
                        return Err(WireRejection::InvalidCommand);
                    }
                }
                PitchTempoChange::Loop(self.tuning.practice_loop)
            }
        };
        if previous == change {
            if let PitchTempoChange::Subtitle(choice) = change {
                self.remember_subtitle(choice);
            }
            return Ok(());
        }
        let lyric_offsets = if let PitchTempoChange::Subtitle(choice) = change {
            Some((self.lyric_offset(choice), self.subtitles.offset))
        } else {
            None
        };
        let request = TuningRequest {
            connection,
            token,
            change,
            previous,
            lyric_offsets,
        };
        worker.try_send(request).map_err(|error| match error {
            mpsc::error::TrySendError::Full(_) => WireRejection::Busy,
            mpsc::error::TrySendError::Closed(_) => WireRejection::InvalidPlaybackState,
        })?;
        self.tuning.pending = Some(request);
        self.publish_tuning();
        Ok(())
    }

    /// Seeks, first ending a practice loop that the target lies outside (LOOP02).
    pub(super) fn seek_leaving_loop(
        &mut self,
        connection: ConnectionId,
        token: PlayToken,
        position_ms: u64,
    ) -> Result<(), WireRejection> {
        let duration_ms = self
            .seek_duration_ms(token)
            .ok_or(WireRejection::InvalidPlaybackState)?;
        if position_ms >= duration_ms {
            return Err(WireRejection::InvalidCommand);
        }
        let outside = self.tuning.practice_loop.is_some_and(|range| {
            position_ms < u64::from(range.start_ms()) || position_ms >= u64::from(range.end_ms())
        });
        if outside {
            self.request_tuning(connection, token, PitchTempoChange::Loop(None))?;
        }
        self.request_seek(connection, token, position_ms)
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
                PitchTempoChange::Subtitle(choice) => {
                    self.remember_subtitle(choice);
                    if let Some((offset, _)) = request.lyric_offsets {
                        self.subtitles.offset = offset;
                    }
                }
                PitchTempoChange::LyricOffset(choice, offset) => {
                    self.remember_lyric_offset(choice, offset);
                }
                PitchTempoChange::Pitch(pitch) => self.tuning.pitch = pitch,
                PitchTempoChange::Tempo(tempo) => self.tuning.tempo = tempo,
                PitchTempoChange::VideoOffset(offset) => self.tuning.video_offset = offset,
                PitchTempoChange::Loop(range) => self.tuning.practice_loop = range,
            }
            self.remember_tuning();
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
        if let Some(frame) = self.practice_loop_snapshot() {
            self.broadcast_feature(&frame);
        }
        self.publish_subtitles();
    }
}
