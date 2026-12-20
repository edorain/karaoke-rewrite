use super::{ConnectionId, Session};
use crate::{
    lyrics_worker::Lookup,
    player_worker::lyrics::{Install, Installed},
};
use karaoke_core::{ClientId, PlayToken, SubtitleChoice};
use karaoke_protocol::{
    Intent, LyricStatus, RetrievedLyrics, ServerMessage, VERSION, WireRejection,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type PendingLookup = (PlayToken, String, BTreeSet<ClientId>);
type Results = Arc<Vec<RetrievedLyrics>>;
#[derive(Default)]
pub(super) struct Lyrics {
    pub(super) workers: Option<super::LyricsWorkers>,
    pending: Option<PendingLookup>,
    entries: BTreeMap<ClientId, (PlayToken, LyricStatus, Results)>,
    pub(super) installing: Option<(ClientId, PlayToken, karaoke_core::SongId)>,
}

impl Lyrics {
    pub(super) fn reset(&mut self) {
        self.pending = None;
        self.entries.clear();
    }

    pub(super) fn frame(
        &self,
        singer: ClientId,
        duration_ms: Option<u64>,
    ) -> Option<ServerMessage> {
        let (token, status, results) = self.entries.get(&singer)?;
        Some(ServerMessage::Lyrics {
            protocol_version: VERSION,
            play_token: token.get(),
            status: *status,
            duration_ms,
            candidates: results.iter().map(|item| item.candidate.clone()).collect(),
        })
    }
}

impl Session {
    pub(super) fn lyrics_command(
        &mut self,
        connection: ConnectionId,
        intent: &Intent,
    ) -> Result<(), WireRejection> {
        let singer = self
            .connections
            .get(&connection)
            .ok_or(WireRejection::Forbidden)?
            .singer;
        if let Intent::FindLyrics { play_token, query } = intent {
            self.find_lyrics(singer, PlayToken::new(*play_token), query)
        } else if let Intent::ChooseLyrics {
            play_token,
            candidate_id,
        } = intent
        {
            self.choose_lyrics(singer, PlayToken::new(*play_token), *candidate_id)
        } else {
            Err(WireRejection::InvalidCommand)
        }
    }

    fn find_lyrics(
        &mut self,
        singer: ClientId,
        token: PlayToken,
        query: &str,
    ) -> Result<(), WireRejection> {
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 128 || query.chars().any(char::is_control) {
            return Err(WireRejection::InvalidCommand);
        }
        if self
            .lyrics
            .installing
            .as_ref()
            .is_some_and(|(client, _, _)| *client == singer)
            || (self.lyrics.entries.len() >= 32 && !self.lyrics.entries.contains_key(&singer))
        {
            return Err(WireRejection::Busy);
        }
        if let Some((active, terms, listeners)) = &mut self.lyrics.pending {
            if *active != token || terms != query {
                return Err(WireRejection::Busy);
            }
            listeners.insert(singer);
        } else {
            let (worker, _) = self
                .lyrics
                .workers
                .as_ref()
                .ok_or(WireRejection::InvalidPlaybackState)?;
            worker
                .try_send(Lookup {
                    token,
                    query: query.to_owned(),
                })
                .map_err(|_error| WireRejection::Busy)?;
            self.lyrics.pending = Some((token, query.to_owned(), BTreeSet::from([singer])));
        }
        self.lyrics
            .entries
            .insert(singer, (token, LyricStatus::Searching, Arc::default()));
        self.publish_lyrics(singer);
        Ok(())
    }

    pub(super) fn lyrics_found(
        &mut self,
        request: &Lookup,
        result: Result<Vec<RetrievedLyrics>, LyricStatus>,
    ) {
        if self
            .lyrics
            .pending
            .as_ref()
            .is_none_or(|(token, query, _)| *token != request.token || *query != request.query)
        {
            return;
        }
        let Some((token, _, listeners)) = self.lyrics.pending.take() else {
            return;
        };
        let (status, results) = match result {
            Ok(results) if results.is_empty() => (LyricStatus::Empty, Arc::default()),
            Ok(results) => (LyricStatus::Results, Arc::new(results)),
            Err(status) => (status, Arc::default()),
        };
        tracing::debug!(play_token = token.get(), ?status, "lyrics lookup finished");
        for singer in listeners {
            self.lyrics
                .entries
                .insert(singer, (token, status, Arc::clone(&results)));
            self.publish_lyrics(singer);
        }
    }

    fn choose_lyrics(
        &mut self,
        singer: ClientId,
        token: PlayToken,
        id: u64,
    ) -> Result<(), WireRejection> {
        if self.lyrics.installing.is_some()
            || self.tuning.pending.is_some()
            || self.edits.has_pending()
        {
            return Err(WireRejection::Busy);
        }
        let (generation, status, results) = self
            .lyrics
            .entries
            .get(&singer)
            .ok_or(WireRejection::InvalidCommand)?;
        if *generation != token || *status == LyricStatus::Searching {
            return Err(WireRejection::InvalidCommand);
        }
        let item = results
            .iter()
            .find(|result| result.candidate.id == id)
            .ok_or(WireRejection::InvalidCommand)?;
        let (_, worker) = self
            .lyrics
            .workers
            .as_ref()
            .ok_or(WireRejection::InvalidPlaybackState)?;
        let source = self
            .tuning
            .source
            .ok_or(WireRejection::InvalidPlaybackState)?;
        let current = self
            .state
            .current()
            .ok_or(WireRejection::InvalidPlaybackState)?;
        worker
            .try_send(Install {
                token,
                song: current.entry.song.clone(),
                source,
                item: item.clone(),
                existing: self
                    .subtitles
                    .local
                    .iter()
                    .map(|(id, version)| {
                        (*id, (*version, self.lyric_offset(SubtitleChoice::new(*id))))
                    })
                    .collect(),
                previous: self.subtitles.selected,
                previous_offset: self.subtitles.offset,
            })
            .map_err(|_error| WireRejection::Busy)?;
        if let Some((_, status, _)) = self.lyrics.entries.get_mut(&singer) {
            *status = LyricStatus::Installing;
        }
        self.lyrics.installing = Some((singer, token, current.entry.song.clone()));
        self.publish_lyrics(singer);
        self.publish_subtitles();
        Ok(())
    }

    pub(super) fn lyrics_installed(&mut self, installed: Installed) {
        let Some((singer, token, _)) = self.lyrics.installing.take() else {
            return;
        };
        if token != installed.token
            || self
                .state
                .current()
                .is_none_or(|current| current.play_token != token)
        {
            self.publish_subtitles();
            return;
        }
        let status = if let Some((track, version)) = installed.track {
            self.subtitles.local.insert(track.id, version);
            if let Some(tracks) = &mut self.subtitles.tracks
                && !tracks.iter().any(|existing| existing.id == track.id)
            {
                tracks.push(track.clone());
            }
            if installed.selected {
                self.remember_subtitle(SubtitleChoice::new(track.id));
                self.remember_lyric_offset(SubtitleChoice::new(track.id), installed.offset);
                LyricStatus::Selected
            } else {
                LyricStatus::InstallationFailed
            }
        } else {
            LyricStatus::InstallationFailed
        };
        if let Some((_, previous, _)) = self.lyrics.entries.get_mut(&singer) {
            *previous = status;
        }
        self.publish_lyrics(singer);
        self.publish_subtitles();
    }

    pub(super) fn lyric_duration(&self) -> Option<u64> {
        if let Some(ServerMessage::SeekRange { duration_ms, .. }) = self.seek_snapshot() {
            Some(duration_ms)
        } else {
            None
        }
    }

    fn publish_lyrics(&mut self, singer: ClientId) {
        let Some(frame) = self.lyrics.frame(singer, self.lyric_duration()) else {
            return;
        };
        let dropped: Vec<_> = self
            .connections
            .iter()
            .filter(|(_, connection)| {
                connection.singer == singer && connection.outbound.try_send(frame.clone()).is_err()
            })
            .map(|(&id, _)| id)
            .collect();
        for id in dropped {
            self.disconnect(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::{ReceiptRequest, SubtitleRestore};
    use karaoke_core::{PlaybackObservation, SongId, SubtitleChoice};
    use karaoke_protocol::{WireRole, WireSubtitleTrack, decode_lyric_candidates};
    use tokio::sync::{mpsc, oneshot};
    use tokio_util::sync::CancellationToken;

    fn join(
        session: &mut Session,
        role: WireRole,
    ) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
        let (sender, receiver) = mpsc::channel(64);
        let connection = session
            .join(role, None, sender, CancellationToken::new())
            .unwrap();
        (connection, receiver)
    }

    fn send(session: &mut Session, connection: ConnectionId, command_id: u64, command: Intent) {
        session.command(
            connection,
            ReceiptRequest {
                command_id,
                expected_revision: None,
                command,
            },
        );
    }

    fn load(
        session: &mut Session,
        token: PlayToken,
    ) -> crate::player_worker::remembered::SourceVersion {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("song.mp4");
        std::fs::write(&file, b"source").unwrap();
        let version = crate::player_worker::remembered::SourceVersion::from(
            &std::fs::metadata(file).unwrap(),
        );
        session.source_tuning(token, Some(version));
        let (reply, _response) = oneshot::channel();
        session.subtitle_source(token, vec![], reply);
        session.subtitle_loaded(token, SubtitleChoice::new(0), SubtitleRestore::Retained);
        session.player_observed(PlaybackObservation::Loaded(token));
        version
    }

    #[test]
    fn lyric_lookup_shares_work_and_keeps_candidates_private_until_activation() {
        let song = SongId::new("song.mp4".into()).unwrap();
        let mut session = Session::new(BTreeSet::from([song]));
        let (host, _host_frames) = join(&mut session, WireRole::Host);
        let (guest, _guest_frames) = join(&mut session, WireRole::Guest);
        let (other, _other_frames) = join(&mut session, WireRole::Guest);
        let (lookup, mut searches) = mpsc::channel(1);
        let (install, mut installs) = mpsc::channel(1);
        session.lyrics.workers = Some((lookup, install));
        send(
            &mut session,
            guest,
            1,
            Intent::AddToQueue {
                song_id: "song.mp4".into(),
            },
        );
        let token = session.state.current().unwrap().play_token;
        let version = load(&mut session, token);
        let search = Intent::FindLyrics {
            play_token: token.get(),
            query: "Song".into(),
        };
        send(&mut session, guest, 2, search.clone());
        send(&mut session, host, 1, search);
        let request = searches.try_recv().unwrap();
        assert!(searches.try_recv().is_err());
        let lyrics = decode_lyric_candidates(br#"[{"id":42,"trackName":"Song","artistName":"Singer","albumName":"Album","duration":120,"instrumental":false,"syncedLyrics":"[00:01.00] line"}]"#).unwrap();
        session.lyrics_found(&request, Ok(lyrics));
        let choose = Intent::ChooseLyrics {
            play_token: token.get(),
            candidate_id: 42,
        };
        send(&mut session, other, 1, choose.clone());
        assert!(installs.try_recv().is_err());
        send(&mut session, guest, 3, choose.clone());
        assert_eq!(installs.try_recv().unwrap().item.candidate.id, 42);
        send(&mut session, guest, 3, choose);
        assert!(installs.try_recv().is_err());
        session.lyrics_installed(Installed {
            token,
            track: Some((
                WireSubtitleTrack {
                    id: 1,
                    label: "LRCLIB".into(),
                },
                version,
            )),
            selected: true,
            offset: karaoke_core::LyricOffset::NEUTRAL,
        });
        assert!(matches!(
            session.subtitle_snapshot(),
            Some(ServerMessage::Subtitles {
                selected: 1,
                changing: false,
                ..
            })
        ));
    }
    #[test]
    fn skipped_lookup_cannot_install_a_recording_for_the_next_generation() {
        let song = SongId::new("song.mp4".into()).unwrap();
        let mut session = Session::new(BTreeSet::from([song]));
        let (guest, _frames) = join(&mut session, WireRole::Guest);
        let (lookup, mut searches) = mpsc::channel(1);
        let (install, mut installs) = mpsc::channel(1);
        session.lyrics.workers = Some((lookup, install));
        for command_id in [1, 2] {
            send(
                &mut session,
                guest,
                command_id,
                Intent::AddToQueue {
                    song_id: "song.mp4".into(),
                },
            );
        }
        let token = session.state.current().unwrap().play_token;
        load(&mut session, token);
        send(
            &mut session,
            guest,
            3,
            Intent::FindLyrics {
                play_token: token.get(),
                query: "Song".into(),
            },
        );
        let request = searches.try_recv().unwrap();
        send(&mut session, guest, 4, Intent::Skip);
        let next = session.state.current().unwrap().play_token;
        assert_ne!(next, token);
        load(&mut session, next);
        let lyrics = decode_lyric_candidates(br#"[{"id":42,"trackName":"Song","artistName":"Singer","albumName":"Album","duration":120,"instrumental":false,"syncedLyrics":"[00:01.00] line"}]"#).unwrap();
        session.lyrics_found(&request, Ok(lyrics));
        send(
            &mut session,
            guest,
            5,
            Intent::ChooseLyrics {
                play_token: next.get(),
                candidate_id: 42,
            },
        );
        assert!(installs.try_recv().is_err());
        assert!(matches!(
            session.subtitle_snapshot(),
            Some(ServerMessage::Subtitles {
                selected: 0,
                changing: false,
                ..
            })
        ));
    }
}
