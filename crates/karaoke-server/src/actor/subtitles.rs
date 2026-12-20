use karaoke_core::{PlayToken, Playback, SongId, SubtitleChoice};
use karaoke_protocol::{ServerMessage, VERSION, WireRejection, WireSubtitleTrack};
use tokio::sync::{oneshot, watch};
use tracing::debug;

use super::{Session, SubtitleMessage, SubtitleRestore};
use crate::player_worker::remembered::subtitles::{Choices, Persistence};

#[derive(Default)]
pub(super) struct Subtitles {
    tracks: Option<Vec<WireSubtitleTrack>>,
    selected: SubtitleChoice,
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
            SubtitleMessage::Source(token, tracks, reply) => {
                self.subtitle_source(token, tracks, reply);
            }
            SubtitleMessage::Loaded(token, selected, restored) => {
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
            changing: self.tuning.pending.is_some(),
        })
    }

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
        if let Some(&(version, choice)) = self.subtitles.remembered.get(song) {
            if Some(version) == self.tuning.source && self.subtitles.available(choice) {
                return Some(choice);
            }
            self.subtitles.remembered.remove(song);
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
            self.subtitles.remembered.remove(&current.entry.song);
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
            self.subtitles
                .remembered
                .insert(current.entry.song.clone(), (source, choice));
            self.subtitles.persist();
        }
    }

    pub(super) fn migrate_subtitles(&mut self, previous: &SongId, next: Option<&SongId>) {
        if let Some(saved) = self.subtitles.remembered.remove(previous)
            && let Some(next) = next
        {
            self.subtitles.remembered.insert(next.clone(), saved);
        }
        self.subtitles.persist();
    }

    pub(super) fn prune_subtitles(&mut self) {
        self.subtitles
            .remembered
            .retain(|song, _| self.state.has_song(song));
        self.subtitles.persist();
    }

    pub(super) fn publish_subtitles(&mut self) {
        if let Some(frame) = self.subtitle_snapshot() {
            self.broadcast_feature(&frame);
        }
    }
}
