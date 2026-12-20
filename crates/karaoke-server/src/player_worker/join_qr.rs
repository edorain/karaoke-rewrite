//! Synchronizes the shared join QR with the current mpv generation.

use karaoke_core::PlayToken;
use karaoke_player::MpvPlayer;
use tokio::sync::watch;

use super::{Mode, Selection};

pub(crate) struct JoinQrOverlay {
    desired: watch::Receiver<bool>,
    drawing: String,
    applied: Option<(PlayToken, bool)>,
    idle: Option<String>,
    idle_attempted: bool,
}

impl JoinQrOverlay {
    pub(crate) const fn new(
        desired: watch::Receiver<bool>,
        drawing: String,
        idle: Option<String>,
    ) -> Self {
        Self {
            desired,
            drawing,
            applied: None,
            idle,
            idle_attempted: false,
        }
    }

    pub(super) fn sync_idle(&mut self, player: &mut MpvPlayer, track: Option<&Selection>) {
        if track.is_some() {
            self.idle_attempted = false;
        } else if !self.idle_attempted
            && let Some(drawing) = &self.idle
        {
            self.idle_attempted = true;
            match player.show_idle(drawing) {
                Ok(()) => tracing::info!("idle TV display started"),
                Err(error) => tracing::warn!(%error, "idle TV display failed"),
            }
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
