//! Synchronizes the shared join QR with the current mpv generation.

use karaoke_core::PlayToken;
use karaoke_player::MpvPlayer;
use tokio::sync::watch;

use super::{Mode, Selection};

pub(crate) struct JoinQrOverlay {
    desired: watch::Receiver<bool>,
    drawing: String,
    applied: Option<(PlayToken, bool)>,
}

impl JoinQrOverlay {
    pub(crate) const fn new(desired: watch::Receiver<bool>, drawing: String) -> Self {
        Self {
            desired,
            drawing,
            applied: None,
        }
    }

    pub(super) fn sync(&mut self, player: &mut MpvPlayer, track: &Selection) {
        if !matches!(track.mode, Mode::Playing | Mode::Paused) {
            return;
        }
        let visible = *self.desired.borrow_and_update();
        let current = (track.token, visible);
        if self.applied == Some(current) {
            return;
        }
        let was_visible = self.applied == Some((track.token, true));
        self.applied = Some(current);
        if (visible || was_visible)
            && let Err(error) = player.set_join_qr(visible.then_some(self.drawing.as_str()))
        {
            tracing::warn!(play_token = track.token.get(), %error, visible, "join QR overlay failed");
        }
    }
}
