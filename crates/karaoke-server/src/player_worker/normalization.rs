//! Applies generation-bound leveling plans to the loaded audio variant.

use std::{fs::File, io, sync::Arc};

use karaoke_core::{NormalizationSettings, PlayToken};
use karaoke_player::MpvPlayer;
use karaoke_protocol::WireAudioMode;
use tokio::sync::{mpsc, watch};

use super::remembered::SourceVersion;
use crate::{
    actor::{LoudnessMessage, Message},
    loudness_worker::Analysis,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Selection {
    pub(crate) token: PlayToken,
    pub(crate) settings: NormalizationSettings,
    pub(crate) settings_revision: u64,
    pub(crate) original: Option<Arc<Analysis>>,
    pub(crate) instrumental: Option<Arc<Analysis>>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Plan {
    pub(crate) selection: Option<Selection>,
}

pub(super) struct Leveling {
    plans: Option<watch::Receiver<Plan>>,
    loaded: Option<Loaded>,
    attempted: Option<Arc<Analysis>>,
    attempted_revision: u64,
    active: bool,
}

struct Loaded {
    token: PlayToken,
    source: SourceVersion,
    audio: Option<SourceVersion>,
    original: Option<SourceVersion>,
    mode: WireAudioMode,
    ready: bool,
    mismatch: Option<(WireAudioMode, SourceVersion, SourceVersion)>,
}

impl Leveling {
    pub(super) const fn new(plans: Option<watch::Receiver<Plan>>) -> Self {
        Self {
            plans,
            loaded: None,
            attempted: None,
            attempted_revision: 0,
            active: false,
        }
    }

    pub(super) fn reset(&mut self) {
        self.loaded = None;
        self.attempted = None;
        self.active = false;
    }

    pub(super) fn capture(&mut self, media: &File, token: PlayToken) {
        if self.plans.is_some() {
            match media.metadata() {
                Ok(metadata) => {
                    let source = SourceVersion::from(&metadata);
                    self.loaded = Some(Loaded {
                        token,
                        source,
                        audio: Some(source),
                        original: Some(source),
                        mode: WireAudioMode::Original,
                        ready: false,
                        mismatch: None,
                    });
                }
                Err(error) => {
                    tracing::warn!(play_token = token.get(), %error, "normalization source unavailable");
                }
            }
        }
    }

    pub(super) fn ready(&mut self, player: &mut MpvPlayer) {
        if let Some(loaded) = &mut self.loaded {
            loaded.ready = true;
            match player.primary_audio_selected() {
                Ok(true) => {}
                Ok(false) => {
                    loaded.original = None;
                    loaded.audio = None;
                    tracing::debug!(
                        play_token = loaded.token.get(),
                        "selected original audio is not the analyzed primary stream"
                    );
                }
                Err(error) => {
                    loaded.original = None;
                    loaded.audio = None;
                    tracing::warn!(play_token = loaded.token.get(), %error, "could not verify primary audio for leveling");
                }
            }
        }
    }

    pub(super) fn selected(&mut self, mode: WireAudioMode, audio: Option<SourceVersion>) {
        if let Some(loaded) = &mut self.loaded {
            loaded.mode = mode;
            loaded.audio = if mode == WireAudioMode::Original {
                loaded.original
            } else {
                audio
            };
        }
    }

    pub(super) fn sync(&mut self, player: &mut MpvPlayer, actor: &mpsc::Sender<Message>) -> bool {
        let Some(loaded) = self.loaded.as_mut().filter(|loaded| loaded.ready) else {
            return true;
        };
        if player.active_token() != Some(loaded.token) {
            return true;
        }
        let Some(plans) = &self.plans else {
            return true;
        };
        let selection = plans
            .borrow()
            .selection
            .clone()
            .filter(|selection| selection.token == loaded.token);
        let settings = selection
            .as_ref()
            .map_or_else(NormalizationSettings::default, |selection| {
                selection.settings
            });
        let revision = selection
            .as_ref()
            .map_or(0, |selection| selection.settings_revision);
        let Ok(analysis) = matching_analysis(loaded, selection, actor) else {
            return false;
        };
        if self.attempted == analysis && self.attempted_revision == revision {
            return true;
        }
        let gains = analysis
            .as_ref()
            .map(|analysis| analysis.measurements.gains.as_slice());
        self.active = if self.attempted.is_none() && analysis.is_none() {
            false
        } else {
            match player.set_loudness_with_peak(gains, settings.peak) {
                Ok(()) => analysis.is_some(),
                Err(error) => {
                    tracing::warn!(play_token = loaded.token.get(), %error, "loudness filter failed; restoring unprocessed audio");
                    if let Err(error) = player.set_loudness(None) {
                        tracing::warn!(play_token = loaded.token.get(), %error, "loudness filter restoration failed");
                    }
                    false
                }
            }
        };
        self.attempted = analysis;
        self.attempted_revision = revision;
        actor
            .blocking_send(Message::Loudness(LoudnessMessage::Applied(
                loaded.token,
                loaded.mode,
                self.active,
                revision,
            )))
            .is_ok()
    }
}

fn matching_analysis(
    loaded: &mut Loaded,
    selection: Option<Selection>,
    actor: &mpsc::Sender<Message>,
) -> io::Result<Option<Arc<Analysis>>> {
    let Some(selection) = selection else {
        return Ok(None);
    };
    let analysis = match loaded.mode {
        WireAudioMode::Original => selection.original,
        WireAudioMode::Instrumental => selection.instrumental,
    };
    let Some(analysis) = analysis else {
        return Ok(None);
    };
    if analysis.source == loaded.source && Some(analysis.audio) == loaded.audio {
        loaded.mismatch = None;
        return Ok(Some(analysis));
    }
    let mismatch = (loaded.mode, analysis.source, analysis.audio);
    if loaded.audio.is_some() && loaded.mismatch != Some(mismatch) {
        loaded.mismatch = Some(mismatch);
        actor
            .blocking_send(Message::Loudness(LoudnessMessage::SourceMismatch(
                loaded.token,
                loaded.mode,
                (analysis.source, analysis.audio),
                analysis.source != loaded.source,
            )))
            .map_err(io::Error::other)?;
    }
    Ok(None)
}
