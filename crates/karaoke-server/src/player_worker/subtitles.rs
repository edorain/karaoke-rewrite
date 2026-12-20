use std::io;

use karaoke_core::{PitchTempoChange, PlayToken};
use karaoke_player::MpvPlayer;
use karaoke_protocol::WireSubtitleTrack;
use tokio::sync::{mpsc, oneshot};
use tracing::warn;

use crate::actor::{Message, SubtitleMessage, SubtitleRestore};

pub(super) fn restore(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    token: PlayToken,
) -> io::Result<()> {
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
            label: track.label,
        })
        .collect();
    let (reply, response) = oneshot::channel();
    actor
        .blocking_send(Message::Subtitles(SubtitleMessage::Source(
            token, tracks, reply,
        )))
        .map_err(io::Error::other)?;
    let choice = response.blocking_recv().map_err(io::Error::other)?;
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
    actor
        .blocking_send(Message::Subtitles(SubtitleMessage::Loaded(
            token, selected, restored,
        )))
        .map_err(io::Error::other)
}
