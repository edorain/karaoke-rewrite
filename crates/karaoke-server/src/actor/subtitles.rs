use std::collections::BTreeMap;

use karaoke_core::{LyricOffset, PlayToken, Playback, SongId, SubtitleChoice};
use karaoke_protocol::{ServerMessage, VERSION, WireRejection, WireSubtitleTrack};
#[cfg(test)]
use tokio::sync::oneshot;
use tokio::sync::watch;
use tracing::debug;

use super::{Session, SubtitleMessage, SubtitleRestore};
use crate::player_worker::remembered::{
    SourceVersion,
    subtitles::{Choices, Persistence, TrackIdentity},
};

#[derive(Default)]
pub(super) struct Subtitles {
    pub(super) tracks: Option<Vec<WireSubtitleTrack>>,
    pub(super) selected: SubtitleChoice,
    pub(super) offset: LyricOffset,
    pub(super) local: BTreeMap<u32, SourceVersion>,
    remembered: Choices,
    persistence: Option<watch::Sender<Choices>>,
}

impl Subtitles {
    pub(super) fn configure(&mut self, (choices, worker): Persistence) {
        self.remembered = choices;
        self.persistence = Some(worker);
    }

    fn persist(&self) {
        if let Some(worker) = &self.persistence {
            worker.send_if_modified(|previous| {
                if *previous == self.remembered {
                    return false;
                }
                previous.clone_from(&self.remembered);
                true
            });
        }
    }

    pub(super) fn reset(&mut self) {
        self.tracks = None;
        self.selected = SubtitleChoice::default();
        self.offset = LyricOffset::NEUTRAL;
        self.local.clear();
    }

    fn available(&self, choice: SubtitleChoice) -> bool {
        choice.get() == 0
            || self
                .tracks
                .as_ref()
                .is_some_and(|tracks| tracks.iter().any(|track| track.id == choice.get()))
    }

    pub(super) fn previous(&self, choice: SubtitleChoice) -> Result<SubtitleChoice, WireRejection> {
        if self.tracks.is_none() || !self.available(choice) {
            return Err(WireRejection::InvalidCommand);
        }
        Ok(self.selected)
    }
}

impl Session {
    pub(super) fn subtitle_message(&mut self, message: SubtitleMessage) {
        match message {
            SubtitleMessage::Source(token, source, reply) => {
                if !matches!(self.state.playback(), Playback::Loading(current) if current.play_token == token)
                {
                    if reply.send((None, LyricOffset::NEUTRAL)).is_err() {
                        debug!(
                            play_token = token.get(),
                            "stale subtitle source disconnected"
                        );
                    }
                    return;
                }
                self.subtitles.local = source.local;
                let choice = self.restore_subtitle(token, source.tracks);
                let offset = self.lyric_offset(choice.unwrap_or(source.default));
                if reply.send((choice, offset)).is_err() {
                    debug!(
                        play_token = token.get(),
                        "subtitle source requester disconnected"
                    );
                }
            }
            SubtitleMessage::Loaded(token, selected, restored, offset) => {
                if matches!(self.state.playback(), Playback::Loading(current) if current.play_token == token)
                {
                    self.subtitles.offset = offset;
                }
                self.subtitle_loaded(token, selected, restored);
            }
        }
    }

    pub(super) fn subtitle_snapshot(&self) -> Option<ServerMessage> {
        Some(ServerMessage::Subtitles {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            tracks: self.subtitles.tracks.clone()?,
            selected: self.subtitles.selected.get(),
            changing: self.tuning.pending.is_some() || self.lyrics.installing.is_some(),
        })
    }

    #[cfg(test)]
    pub(super) fn subtitle_source(
        &mut self,
        token: PlayToken,
        tracks: Vec<WireSubtitleTrack>,
        reply: oneshot::Sender<Option<SubtitleChoice>>,
    ) {
        let choice = self.restore_subtitle(token, tracks);
        if reply.send(choice).is_err() {
            debug!(
                play_token = token.get(),
                "subtitle source requester disconnected"
            );
        }
    }

    fn restore_subtitle(
        &mut self,
        token: PlayToken,
        tracks: Vec<WireSubtitleTrack>,
    ) -> Option<SubtitleChoice> {
        let Playback::Loading(current) = self.state.playback() else {
            return None;
        };
        if current.play_token != token {
            return None;
        }
        self.subtitles.tracks = Some(tracks);
        let song = &current.entry.song;
        let local = &self.subtitles.local;
        let source = self.tuning.source;
        self.subtitles
            .remembered
            .timing
            .retain(|(id, track), (version, _)| {
                id != song
                    || (Some(*version) == source
                        && match track {
                            TrackIdentity::Embedded(id) => {
                                self.subtitles.tracks.as_ref().is_some_and(|tracks| {
                                    tracks.iter().any(|track| track.id == *id)
                                }) && !local.contains_key(id)
                            }
                            TrackIdentity::Local(version) => {
                                local.values().any(|current| current == version)
                            }
                        })
            });
        self.subtitles.persist();
        if let Some(&(version, choice)) = self.subtitles.remembered.selected.get(song) {
            if Some(version) == source {
                let restored = if let Some(identity) = self.subtitles.remembered.local.get(song) {
                    local
                        .iter()
                        .find(|(_, version)| *version == identity)
                        .map(|(id, _)| SubtitleChoice::new(*id))
                } else if self.subtitles.available(choice) && !local.contains_key(&choice.get()) {
                    Some(choice)
                } else {
                    None
                };
                if restored.is_some() {
                    return restored;
                }
            }
            self.subtitles.remembered.remove_selection(song);
            self.subtitles.persist();
            debug!(
                play_token = token.get(),
                song_id = song.as_str(),
                "discarding unavailable remembered subtitle selection"
            );
        }
        None
    }

    pub(super) fn subtitle_loaded(
        &mut self,
        token: PlayToken,
        selected: SubtitleChoice,
        restored: SubtitleRestore,
    ) {
        if !matches!(self.state.playback(), Playback::Loading(current) if current.play_token == token)
        {
            return;
        }
        self.subtitles.selected = selected;
        if restored == SubtitleRestore::FellBack
            && let Some(current) = self.state.current()
        {
            self.subtitles
                .remembered
                .remove_selection(&current.entry.song);
            self.subtitles.persist();
        }
        self.publish_subtitles();
    }

    pub(super) fn remember_subtitle(&mut self, choice: SubtitleChoice) {
        self.subtitles.selected = choice;
        if let Some(source) = self.tuning.source
            && let Some(current) = self.state.current()
            && self.state.has_song(&current.entry.song)
        {
            self.subtitles.remembered.save_selection(
                current.entry.song.clone(),
                source,
                choice,
                self.subtitles.local.get(&choice.get()).copied(),
            );
            self.subtitles.persist();
        }
    }

    pub(super) fn lyric_snapshot(&self) -> Option<ServerMessage> {
        self.subtitles.tracks.as_ref()?;
        Some(ServerMessage::LyricTiming {
            protocol_version: VERSION,
            play_token: self.state.current()?.play_token.get(),
            track_id: self.subtitles.selected.get(),
            offset_ms: self.subtitles.offset.get(),
        })
    }

    fn track_identity(&self, choice: SubtitleChoice) -> TrackIdentity {
        self.subtitles.local.get(&choice.get()).map_or_else(
            || TrackIdentity::Embedded(choice.get()),
            |version| TrackIdentity::Local(*version),
        )
    }

    pub(super) fn lyric_offset(&self, choice: SubtitleChoice) -> LyricOffset {
        if choice.get() == 0 {
            return LyricOffset::NEUTRAL;
        }
        match (self.state.current(), self.tuning.source) {
            (Some(current), Some(source)) => self.subtitles.remembered.offset(
                &current.entry.song,
                source,
                self.track_identity(choice),
            ),
            _ => LyricOffset::NEUTRAL,
        }
    }

    pub(super) fn remember_lyric_offset(&mut self, choice: SubtitleChoice, offset: LyricOffset) {
        self.subtitles.offset = offset;
        if let Some(source) = self.tuning.source
            && let Some(current) = self.state.current()
            && self.state.has_song(&current.entry.song)
            && choice.get() != 0
        {
            let identity = self.track_identity(choice);
            self.subtitles.remembered.save_offset(
                current.entry.song.clone(),
                source,
                identity,
                offset,
            );
            self.subtitles.persist();
        }
    }

    pub(super) fn migrate_subtitles(&mut self, previous: &SongId, next: Option<&SongId>) {
        self.subtitles.remembered.migrate(previous, next);
        self.subtitles.persist();
    }

    pub(super) fn prune_subtitles(&mut self) {
        self.subtitles
            .remembered
            .selected
            .retain(|song, _| self.state.has_song(song));
        self.subtitles
            .remembered
            .local
            .retain(|song, _| self.state.has_song(song));
        self.subtitles
            .remembered
            .timing
            .retain(|(song, _), _| self.state.has_song(song));
        self.subtitles.persist();
    }

    pub(super) fn publish_subtitles(&mut self) {
        if let Some(frame) = self.subtitle_snapshot() {
            self.broadcast_feature(&frame);
        }
        if let Some(frame) = self.lyric_snapshot() {
            self.broadcast_feature(&frame);
        }
    }
}
