//! Draws the actor's room notices over the current mpv generation.

use karaoke_core::PlayToken;
use karaoke_player::MpvPlayer;
use tokio::{sync::mpsc, time::Instant};

use super::{Mode, Selection};
use crate::tv_notices::{Board, Screen, TvMessage, drawing};

pub(crate) struct TvNotices {
    messages: mpsc::Receiver<TvMessage>,
    board: Board,
    drawn: Option<(PlayToken, Option<String>)>,
}

impl TvNotices {
    pub(crate) fn new(messages: mpsc::Receiver<TvMessage>) -> Self {
        Self {
            messages,
            board: Board::default(),
            drawn: None,
        }
    }

    pub(super) fn sync(&mut self, player: &mut MpvPlayer, track: Option<&Selection>) {
        let now = Instant::now();
        while let Ok(message) = self.messages.try_recv() {
            match message {
                TvMessage::Show(item) => self.board.push(item, now),
                TvMessage::Renamed(singer, name) => self.board.rename(singer, &name),
            }
        }
        let screen = track
            .filter(|track| {
                matches!(track.mode, Mode::Playing | Mode::Paused)
                    && player.active_token() == Some(track.token)
            })
            .map_or(Screen::Other, |track| Screen::Song(track.token));
        let wanted = self
            .board
            .current(screen, now)
            .map(|item| drawing(&item.notice));
        let Screen::Song(token) = screen else {
            self.drawn = None;
            return;
        };
        let next = (token, wanted);
        if self.drawn.as_ref() == Some(&next) {
            return;
        }
        let shown_before = matches!(&self.drawn, Some((drawn, Some(_))) if *drawn == token);
        if (next.1.is_some() || shown_before)
            && let Err(error) = player.set_notice(next.1.as_deref())
        {
            tracing::warn!(play_token = token.get(), %error, "TV notice overlay failed");
        }
        self.drawn = Some(next);
    }
}
