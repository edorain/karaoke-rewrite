use super::remembered::SourceVersion;
use karaoke_core::{LyricOffset, PitchTempoChange, PlayToken, SongId, SubtitleChoice};
use karaoke_library::FileMediaStore;
use karaoke_player::MpvPlayer;
use karaoke_protocol::{RetrievedLyrics, WireSubtitleTrack};
use std::{collections::BTreeMap, io};

pub(crate) struct Install {
    pub(crate) token: PlayToken,
    pub(crate) song: SongId,
    pub(crate) source: SourceVersion,
    pub(crate) item: RetrievedLyrics,
    pub(crate) existing: BTreeMap<u32, (SourceVersion, LyricOffset)>,
    pub(crate) previous: SubtitleChoice,
    pub(crate) previous_offset: LyricOffset,
}

pub(crate) struct Installed {
    pub(crate) token: PlayToken,
    pub(crate) track: Option<(WireSubtitleTrack, SourceVersion)>,
    pub(crate) selected: bool,
    pub(crate) offset: LyricOffset,
}

pub(super) fn install(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    request: &Install,
) -> Installed {
    let mut result = Installed {
        token: request.token,
        track: None,
        selected: false,
        offset: LyricOffset::NEUTRAL,
    };
    if player.active_token() != Some(request.token) {
        return result;
    }
    match attach(player, store, request) {
        Ok((track, version)) => {
            let choice = SubtitleChoice::new(track.id);
            let offset = request
                .existing
                .get(&track.id)
                .map_or(LyricOffset::NEUTRAL, |(_, offset)| *offset);
            result.track = Some((track, version));
            if let Err(error) = player
                .tune(PitchTempoChange::Subtitle(choice))
                .and_then(|()| player.tune(PitchTempoChange::LyricOffset(choice, offset)))
            {
                tracing::warn!(play_token = request.token.get(), %error, "could not activate retrieved lyrics");
                if let Err(error) = player
                    .tune(PitchTempoChange::Subtitle(request.previous))
                    .and_then(|()| {
                        player.tune(PitchTempoChange::LyricOffset(
                            request.previous,
                            request.previous_offset,
                        ))
                    })
                {
                    tracing::warn!(play_token = request.token.get(), %error, "could not restore previous subtitle selection");
                }
            } else {
                result.selected = true;
                result.offset = offset;
            }
        }
        Err(error) => {
            tracing::warn!(play_token = request.token.get(), %error, "could not install retrieved lyrics");
        }
    }
    result
}

fn attach(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    request: &Install,
) -> io::Result<(WireSubtitleTrack, SourceVersion)> {
    let metadata = store.open_song(&request.song)?.metadata()?;
    if SourceVersion::from(&metadata) != request.source {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let (name, file) = store.install_lyrics(
        &request.song,
        &metadata,
        request.item.candidate.id,
        &request.item.text,
    )?;
    let version = SourceVersion::from(&file.metadata()?);
    let id = if let Some((id, _)) = request
        .existing
        .iter()
        .find(|(_, (source, _))| *source == version)
    {
        *id
    } else {
        player.add_local_subtitle(&name, &file)?
    };
    Ok((
        WireSubtitleTrack {
            id,
            label: format!(
                "LRCLIB: {} — {}",
                request.item.candidate.title, request.item.candidate.artist
            ),
        },
        version,
    ))
}

pub(super) fn service(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    actor: &tokio::sync::mpsc::Sender<crate::actor::Message>,
    desired: &tokio::sync::watch::Receiver<super::Desired>,
    requests: &mut Option<tokio::sync::mpsc::Receiver<Install>>,
) -> bool {
    let Some(request) = requests
        .as_mut()
        .and_then(|requests| requests.try_recv().ok())
    else {
        return true;
    };
    let current = desired
        .borrow()
        .track
        .as_ref()
        .is_some_and(|track| track.token == request.token);
    let installed = if current {
        install(player, store, &request)
    } else {
        Installed {
            token: request.token,
            track: None,
            selected: false,
            offset: LyricOffset::NEUTRAL,
        }
    };
    actor
        .blocking_send(crate::actor::Message::LyricsInstalled(installed))
        .is_ok()
}
