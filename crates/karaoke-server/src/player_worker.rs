//! Supervised execution of the actor's desired playback state.

use std::{io, time::Duration};

use karaoke_core::{
    EntryId, PlayToken, Playback, PlaybackFailure, PlaybackObservation, SongId, State, Volume,
};
use karaoke_library::FileMediaStore;
use karaoke_player::{MpvOptions, MpvPlayer, Player, PlayerEvent};
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::actor::Message;

const POLL_INTERVAL: Duration = Duration::from_millis(40);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Desired {
    pub(crate) track: Option<Selection>,
    pub(crate) volume: Option<Volume>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Selection {
    pub(crate) entry: EntryId,
    pub(crate) song: SongId,
    pub(crate) token: PlayToken,
    pub(crate) mode: Mode,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Mode {
    Loading,
    Playing,
    Paused,
}

impl From<&State> for Desired {
    fn from(state: &State) -> Self {
        let track = match state.playback() {
            Playback::Idle => None,
            Playback::Loading(current) => Some((current, Mode::Loading)),
            Playback::Playing { current, .. } => Some((current, Mode::Playing)),
            Playback::Paused { current, .. } => Some((current, Mode::Paused)),
        };
        let track = track.map(|(current, mode)| Selection {
            entry: current.entry.id,
            song: current.entry.song.clone(),
            token: current.play_token,
            mode,
        });
        Self {
            track,
            volume: state.volume(),
        }
    }
}

pub(crate) fn run(
    store: &FileMediaStore,
    options: MpvOptions,
    desired: watch::Receiver<Desired>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    let runtime = Handle::current();
    let mut player = MpvPlayer::new(runtime, options);
    follow(&mut player, store, desired, actor, shutdown);
    player.stop()
}

fn follow(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    mut desired: watch::Receiver<Desired>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) {
    let runtime = Handle::current();
    let mut previous = Desired::default();
    while !shutdown.is_cancelled() {
        let next = desired.borrow_and_update().clone();
        let result = reconcile(player, store, &previous, &next);
        previous = next;
        if let Err(failure) = result {
            if !report_failure(player, actor, previous.track.as_ref(), &failure) {
                break;
            }
        } else if let Some(token) = player.active_token() {
            if !poll(player, actor, token) {
                break;
            }
        } else {
            // watch::Receiver::changed and cancellation are cancel safe.
            let changed = runtime.block_on(async {
                tokio::select! {
                    () = shutdown.cancelled() => false,
                    change = desired.changed() => change.is_ok(),
                }
            });
            if !changed {
                break;
            }
        }
    }
}

struct Failure {
    reason: PlaybackFailure,
    error: io::Error,
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self {
            reason: failure_reason(error.kind()),
            error,
        }
    }
}

fn reconcile(
    player: &mut MpvPlayer,
    store: &FileMediaStore,
    previous: &Desired,
    next: &Desired,
) -> Result<(), Failure> {
    let old = previous.track.as_ref();
    let new = next.track.as_ref();
    let old_token = old.map(|track| track.token);
    let new_token = new.map(|track| track.token);
    if old_token != new_token {
        player.stop()?;
        if let Some(track) = new {
            if let Some(volume) = next.volume {
                player.set_volume(volume)?;
            }
            let media = store.open_song(&track.song).map_err(|error| Failure {
                reason: PlaybackFailure::SourceUnavailable,
                error,
            })?;
            debug!(
                entry_id = track.entry.get(),
                play_token = track.token.get(),
                "loading media into mpv"
            );
            player.load_file(media, track.token)?;
        }
        return Ok(());
    }
    if player.active_token().is_none() {
        return Ok(());
    }
    if let Some(volume) = next
        .volume
        .filter(|volume| Some(*volume) != previous.volume)
    {
        player.set_volume(volume)?;
    }
    if new.map(|track| track.mode) != old.map(|track| track.mode) {
        match new.map(|track| track.mode) {
            Some(Mode::Playing) => player.resume()?,
            Some(Mode::Paused) => player.pause()?,
            Some(Mode::Loading) | None => {}
        }
    }
    Ok(())
}

fn poll(player: &mut MpvPlayer, actor: &mpsc::Sender<Message>, token: PlayToken) -> bool {
    let observation = match player.poll_event(POLL_INTERVAL) {
        Ok(None) => return true,
        Ok(Some(PlayerEvent::Loaded(token))) => PlaybackObservation::Loaded(token),
        Ok(Some(PlayerEvent::Position { token, elapsed })) => {
            PlaybackObservation::Position { token, elapsed }
        }
        Ok(Some(PlayerEvent::Ended(token))) => {
            stop_after_terminal(player);
            PlaybackObservation::Ended(token)
        }
        Ok(Some(PlayerEvent::Error { token, kind })) => {
            stop_after_terminal(player);
            PlaybackObservation::Error {
                token,
                reason: failure_reason(kind),
            }
        }
        Err(error) => {
            let reason = failure_reason(error.kind());
            warn!(play_token = token.get(), %error, "mpv observation failed");
            stop_after_terminal(player);
            PlaybackObservation::Error { token, reason }
        }
    };
    actor
        .blocking_send(Message::PlayerObserved(observation))
        .is_ok()
}

fn report_failure(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    track: Option<&Selection>,
    failure: &Failure,
) -> bool {
    stop_after_terminal(player);
    let Some(track) = track else {
        warn!(error = %failure.error, "idle player operation failed");
        return true;
    };
    warn!(entry_id = track.entry.get(), play_token = track.token.get(), error = %failure.error, "player operation failed");
    let observation = PlaybackObservation::Error {
        token: track.token,
        reason: failure.reason,
    };
    actor
        .blocking_send(Message::PlayerObserved(observation))
        .is_ok()
}

fn stop_after_terminal(player: &mut MpvPlayer) {
    if let Err(error) = player.stop() {
        warn!(%error, "mpv cleanup failed");
    }
}

const fn failure_reason(kind: io::ErrorKind) -> PlaybackFailure {
    if matches!(
        kind,
        io::ErrorKind::BrokenPipe | io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
    ) {
        PlaybackFailure::EngineExited
    } else {
        PlaybackFailure::EngineOperation
    }
}
