use std::{collections::BTreeMap, io};

use karaoke_core::{LyricOffset, PitchTempoChange, PlayToken, SongId};
use karaoke_library::FileMediaStore;
use karaoke_player::MpvPlayer;
use karaoke_protocol::WireSubtitleTrack;
use tokio::sync::{mpsc, oneshot};
use tracing::warn;

use super::remembered::SourceVersion;
use crate::actor::{Message, SubtitleMessage, SubtitleRestore, SubtitleSource};

pub(super) fn restore(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    token: PlayToken,
    (store, song): (&FileMediaStore, &SongId),
) -> io::Result<()> {
    let local = attach(player, store, song, token);
    let (tracks, default) = match player.subtitles() {
        Ok(value) => value,
        Err(error) => {
            warn!(play_token = token.get(), %error, "could not discover subtitles");
            return Ok(());
        }
    };
    let tracks = tracks
        .into_iter()
        .map(|track| WireSubtitleTrack {
            id: track.id,
            label: if local.contains_key(&track.id) {
                track.label
            } else {
                format!("Embedded: {}", track.label)
            },
        })
        .collect();
    let (reply, response) = oneshot::channel();
    actor
        .blocking_send(Message::Subtitles(SubtitleMessage::Source(
            token,
            SubtitleSource {
                tracks,
                local,
                default,
            },
            reply,
        )))
        .map_err(io::Error::other)?;
    let (choice, offset) = response.blocking_recv().map_err(io::Error::other)?;
    let (selected, restored) = if let Some(choice) = choice.filter(|choice| *choice != default) {
        match player.tune(PitchTempoChange::Subtitle(choice)) {
            Ok(()) => (choice, SubtitleRestore::Retained),
            Err(error) => {
                warn!(play_token = token.get(), %error, "could not restore subtitle selection");
                player.tune(PitchTempoChange::Subtitle(default))?;
                (default, SubtitleRestore::FellBack)
            }
        }
    } else {
        (default, SubtitleRestore::Retained)
    };
    let offset = if restored == SubtitleRestore::Retained && selected.get() != 0 {
        restore_offset(player, token, selected, offset)?
    } else {
        LyricOffset::NEUTRAL
    };
    actor
        .blocking_send(Message::Subtitles(SubtitleMessage::Loaded(
            token, selected, restored, offset,
        )))
        .map_err(io::Error::other)
}

fn restore_offset(
    player: &mut MpvPlayer,
    token: PlayToken,
    selected: karaoke_core::SubtitleChoice,
    offset: LyricOffset,
) -> io::Result<LyricOffset> {
    match player.tune(PitchTempoChange::LyricOffset(selected, offset)) {
        Ok(()) => Ok(offset),
        Err(error) => {
            warn!(play_token = token.get(), %error, "could not restore lyric timing");
            player.tune(PitchTempoChange::LyricOffset(
                selected,
                LyricOffset::NEUTRAL,
            ))?;
            Ok(LyricOffset::NEUTRAL)
        }
    }
}

fn attach(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    song: &SongId,
    token: PlayToken,
) -> BTreeMap<u32, SourceVersion> {
    let mut local = BTreeMap::new();
    let files = match store.local_subtitles(song) {
        Ok(files) => files,
        Err(error) => {
            warn!(play_token = token.get(), song_id = song.as_str(), %error, "could not inspect local subtitles");
            return local;
        }
    };
    for candidate in files {
        let result = candidate.and_then(|(name, file)| {
            let version = SourceVersion::from(&file.metadata()?);
            let id = player
                .add_local_subtitle(&name, &file)
                .map_err(|error| io::Error::other(format!("{name}: {error}")))?;
            Ok((id, version))
        });
        match result {
            Ok((id, version)) => {
                local.insert(id, version);
            }
            Err(error) => {
                warn!(play_token = token.get(), song_id = song.as_str(), %error, "skipping unusable local subtitle");
            }
        }
    }
    local
}
