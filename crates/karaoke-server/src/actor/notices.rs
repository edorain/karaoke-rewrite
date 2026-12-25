//! Passes room events from accepted changes to the TV notice board.

use std::time::Duration;

use karaoke_core::{Applied, ClientId, Event, PlayToken};
use karaoke_protocol::Intent;
use tokio::sync::mpsc;
use tracing::debug;

use super::Session;
use crate::tv_notices::{Cause, TvMessage, UpNextWatch, announce};

#[derive(Debug, Default)]
pub(super) struct Notices {
    pub(super) sender: Option<mpsc::Sender<TvMessage>>,
    /// Who or what caused the change about to be published.
    pub(super) cause: Cause,
    pub(super) up_next: UpNextWatch,
}

/// What an accepted intent means for the notices it causes.
pub(super) fn cause(intent: &Intent, singer: ClientId) -> Cause {
    if *intent == Intent::Skip {
        Cause::Skip(singer)
    } else if *intent == Intent::UndoSkip {
        Cause::UndoSkip
    } else {
        Cause::Other
    }
}

impl Session {
    /// Records a reported media length for Up next, then for seeking.
    pub(super) fn media_length(&mut self, token: PlayToken, length: Duration) {
        self.notices.up_next.length(token, length);
        self.seek_duration(token, length);
    }

    /// Sends the TV notices for a change before it replaces the current state.
    pub(super) fn announce(&mut self, applied: &Applied, cause: Cause) {
        let Some(sender) = &self.notices.sender else {
            return;
        };
        let mut messages: Vec<TvMessage> =
            announce(&self.state, &applied.events, &applied.state, cause)
                .into_iter()
                .map(TvMessage::Show)
                .collect();
        for event in &applied.events {
            if let Event::PlaybackPosition { token, elapsed } = event
                && let Some(item) = self
                    .notices
                    .up_next
                    .position(&applied.state, *token, *elapsed)
            {
                messages.push(TvMessage::Show(item));
            }
            if let Event::SingerRenamed { singer, name, .. } = event {
                messages.push(TvMessage::Renamed(*singer, name.as_str().to_owned()));
            }
        }
        for message in messages {
            if sender.try_send(message).is_err() {
                debug!("TV notice dropped because the player worker is busy");
            }
        }
    }
}
