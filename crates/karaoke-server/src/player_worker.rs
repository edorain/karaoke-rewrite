//! Supervised execution of the actor's desired playback state.

use std::{
    fs::{File, Metadata},
    io,
    sync::Arc,
    time::Duration,
};

use karaoke_core::{
    EntryId, PlayToken, Playback, PlaybackFailure, PlaybackObservation, SongId, State, Volume,
};
use karaoke_jobs::Separator;
use karaoke_library::FileMediaStore;
use karaoke_player::{MpvOptions, MpvPlayer, Player, PlayerEvent};
use karaoke_protocol::WireAudioMode;
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::actor::{ConnectionId, Message};

pub mod join_qr;
/// Retrieved lyric installation.
pub mod lyrics;
pub mod normalization;
pub mod notices;
pub mod remembered;
mod subtitles;
pub(crate) use join_qr::JoinQrOverlay;
use normalization::{Leveling, Plan};
pub(crate) use notices::TvNotices;
use remembered::{Settings, SourceVersion};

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
    LoadingInstrumental,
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

#[cfg(test)]
pub(crate) fn run(
    store: &FileMediaStore,
    options: MpvOptions,
    desired: watch::Receiver<Desired>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    run_with_audio(
        Sources { store, audio: None },
        options,
        desired,
        actor,
        shutdown,
    )
}

#[derive(Clone, Copy)]
pub(crate) struct AudioRequest {
    pub(crate) token: PlayToken,
    pub(crate) mode: WireAudioMode,
}

pub(crate) struct AudioInput {
    separator: Arc<Separator>,
    requests: mpsc::Receiver<AudioRequest>,
    source: Option<(File, Metadata)>,
}

pub(crate) struct Sources<'a> {
    pub(crate) store: &'a FileMediaStore,
    pub(crate) audio: Option<AudioInput>,
}

#[cfg(test)]
pub(crate) fn run_with_audio(
    sources: Sources<'_>,
    options: MpvOptions,
    desired: watch::Receiver<Desired>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    run_with_controls(
        sources,
        options,
        Controls {
            desired,
            seeks: None,
            tuning: None,
        },
        actor,
        shutdown,
    )
}

#[derive(Clone, Copy)]
pub(crate) struct SeekRequest {
    pub(crate) connection: ConnectionId,
    pub(crate) token: PlayToken,
    pub(crate) position: Duration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TuningRequest {
    pub(crate) connection: ConnectionId,
    pub(crate) token: PlayToken,
    pub(crate) change: karaoke_core::PitchTempoChange,
    pub(crate) previous: karaoke_core::PitchTempoChange,
    pub(crate) lyric_offsets: Option<(karaoke_core::LyricOffset, karaoke_core::LyricOffset)>,
}

pub(crate) struct Controls {
    pub(crate) desired: watch::Receiver<Desired>,
    pub(crate) seeks: Option<mpsc::Receiver<SeekRequest>>,
    pub(crate) tuning: Option<mpsc::Receiver<TuningRequest>>,
}

#[cfg(test)]
pub(crate) fn run_with_controls(
    sources: Sources<'_>,
    options: MpvOptions,
    controls: Controls,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    run_engine(
        sources,
        options,
        (controls, None, None, None, None, None),
        actor,
        shutdown,
    )
}

pub(crate) fn run_with_normalization(
    sources: Sources<'_>,
    options: MpvOptions,
    controls: NormalizationControls,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    run_engine(
        sources,
        options,
        (
            controls.0,
            controls.1,
            Some(actor),
            controls.2,
            controls.3,
            controls.4,
        ),
        actor,
        shutdown,
    )
}

type NormalizationControls = (
    Controls,
    Option<watch::Receiver<Plan>>,
    Option<JoinQrOverlay>,
    Option<mpsc::Receiver<lyrics::Install>>,
    Option<TvNotices>,
);

type EngineControls<'a> = (
    Controls,
    Option<watch::Receiver<Plan>>,
    Option<&'a mpsc::Sender<Message>>,
    Option<JoinQrOverlay>,
    Option<mpsc::Receiver<lyrics::Install>>,
    Option<TvNotices>,
);

fn run_engine(
    sources: Sources<'_>,
    options: MpvOptions,
    controls: EngineControls<'_>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) -> io::Result<()> {
    let runtime = Handle::current();
    let mut player = MpvPlayer::new(runtime, options);
    follow(&mut player, sources, controls, actor, shutdown);
    player.stop()
}

fn follow(
    player: &mut MpvPlayer,
    mut sources: Sources<'_>,
    (controls, plans, subtitle_actor, mut join_qr, mut lyrics, mut notices): EngineControls<'_>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) {
    let mut startup = Startup::new(&controls, actor, subtitle_actor, plans);
    let Controls {
        mut desired,
        mut seeks,
        mut tuning,
    } = controls;
    let mut previous = Desired::default();
    while !shutdown.is_cancelled() && !service_exit(player, shutdown) {
        let next = desired.borrow_and_update().clone();
        let result = reconcile(player, &mut sources, &previous, &next, &mut startup);
        previous = next;
        if let Err(failure) = &result
            && !report_failure(player, actor, previous.track.as_ref(), failure)
        {
            break;
        }
        sync_screen(player, (&mut join_qr, &mut notices), &previous);
        if result.is_err() {
            continue;
        }
        if let Some(input) = &mut sources.audio
            && !service_audio(player, actor, &desired, input, &mut startup.leveling)
        {
            break;
        }
        if let Some(request) = seeks.as_mut().and_then(|requests| requests.try_recv().ok())
            && !service_seek(player, actor, &desired, request)
        {
            break;
        }
        if let Some(request) = tuning
            .as_mut()
            .and_then(|requests| requests.try_recv().ok())
            && !service_tuning(player, actor, &desired, request)
        {
            break;
        }
        if !lyrics::service(player, sources.store, actor, &desired, &mut lyrics) {
            break;
        }
        if let Some(track) = previous
            .track
            .as_ref()
            .filter(|track| player.active_token() == Some(track.token))
        {
            if let Some(overlay) = &mut join_qr {
                overlay.sync(player, track);
            }
            if !poll(player, actor, track, &sources, &mut startup) {
                break;
            }
        } else if !player.has_idle_display() {
            let changed = wait_for_desired(&mut desired, shutdown);
            if !changed {
                break;
            }
        }
    }
}

/// Keeps the idle join screen and the room notices in step with the current track.
fn sync_screen(
    player: &mut MpvPlayer,
    (join_qr, notices): (&mut Option<JoinQrOverlay>, &mut Option<TvNotices>),
    desired: &Desired,
) {
    let track = desired.track.as_ref();
    if let Some(overlay) = join_qr {
        overlay.sync_idle(player, track);
    }
    if let Some(board) = notices {
        board.sync(player, track);
    }
}

fn service_exit(player: &mut MpvPlayer, shutdown: &CancellationToken) -> bool {
    match player.exit_requested(POLL_INTERVAL) {
        Ok(true) => {
            tracing::info!("host requested session shutdown from the TV window");
            shutdown.cancel();
            true
        }
        Ok(false) => false,
        Err(error) => {
            warn!(%error, "TV exit controls failed");
            if player.has_idle_display() {
                stop_after_terminal(player);
            }
            false
        }
    }
}

fn wait_for_desired(desired: &mut watch::Receiver<Desired>, shutdown: &CancellationToken) -> bool {
    // watch::Receiver::changed and cancellation are cancel safe.
    Handle::current().block_on(async {
        tokio::select! {
            () = shutdown.cancelled() => false,
            change = desired.changed() => change.is_ok(),
        }
    })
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

struct Startup<'a> {
    actor: Option<&'a mpsc::Sender<Message>>,
    subtitle_actor: Option<&'a mpsc::Sender<Message>>,
    settings: Option<Settings>,
    seeks_enabled: bool,
    leveling: Leveling,
}

impl<'a> Startup<'a> {
    const fn new(
        controls: &Controls,
        actor: &'a mpsc::Sender<Message>,
        subtitle_actor: Option<&'a mpsc::Sender<Message>>,
        plans: Option<watch::Receiver<Plan>>,
    ) -> Self {
        Self {
            actor: if controls.tuning.is_some() {
                Some(actor)
            } else {
                None
            },
            subtitle_actor,
            settings: None,
            seeks_enabled: controls.seeks.is_some(),
            leveling: Leveling::new(plans),
        }
    }

    fn capture(&mut self, media: &File, token: PlayToken) -> io::Result<()> {
        if let Some(actor) = self.actor {
            let source = match media.metadata() {
                Ok(metadata) => Some(SourceVersion::from(&metadata)),
                Err(error) => {
                    warn!(play_token = token.get(), %error, "could not identify source for remembered tuning");
                    None
                }
            };
            let (reply, response) = tokio::sync::oneshot::channel();
            actor
                .blocking_send(Message::TuningSource(token, source, reply))
                .map_err(io::Error::other)?;
            self.settings = Some(response.blocking_recv().map_err(io::Error::other)?);
        }
        Ok(())
    }

    fn finish(&mut self, player: &mut MpvPlayer, token: PlayToken) -> io::Result<()> {
        if let Some(settings) = self.settings.take()
            && let Some(actor) = self.actor
        {
            let settings = if let Err(error) = settings.apply(player) {
                warn!(play_token = token.get(), %error, "remembered tuning failed; restoring neutral settings");
                player.tune(karaoke_core::PitchTempoChange::Pitch(
                    karaoke_core::Semitones::NEUTRAL,
                ))?;
                player.tune(karaoke_core::PitchTempoChange::Tempo(
                    karaoke_core::Tempo::NORMAL,
                ))?;
                player.tune(karaoke_core::PitchTempoChange::VideoOffset(
                    karaoke_core::VideoOffset::NEUTRAL,
                ))?;
                Settings::default()
            } else {
                settings
            };
            actor
                .blocking_send(Message::StartupTuningFinished(token, settings))
                .map_err(io::Error::other)?;
        }
        Ok(())
    }
}

fn reconcile(
    player: &mut MpvPlayer,
    sources: &mut Sources<'_>,
    previous: &Desired,
    next: &Desired,
    startup: &mut Startup<'_>,
) -> Result<(), Failure> {
    let old = previous.track.as_ref();
    let new = next.track.as_ref();
    let old_token = old.map(|track| track.token);
    let new_token = new.map(|track| track.token);
    if old_token != new_token {
        startup.settings = None;
        startup.leveling.reset();
        player.stop()?;
        if let Some(input) = &mut sources.audio {
            input.source = None;
        }
        if let Some(track) = new {
            if let Some(volume) = next.volume {
                player.set_volume(volume)?;
            }
            let media = sources
                .store
                .open_song(&track.song)
                .map_err(|error| Failure {
                    reason: PlaybackFailure::SourceUnavailable,
                    error,
                })?;
            debug!(
                entry_id = track.entry.get(),
                play_token = track.token.get(),
                "loading media into mpv"
            );
            if let Some(input) = &mut sources.audio {
                input.capture_source(&media, &track.song);
            }
            startup.capture(&media, track.token)?;
            startup.leveling.capture(&media, track.token);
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
            Some(Mode::Loading | Mode::LoadingInstrumental) | None => {}
        }
    }
    Ok(())
}

impl AudioInput {
    pub(crate) const fn new(
        separator: Arc<Separator>,
        requests: mpsc::Receiver<AudioRequest>,
    ) -> Self {
        Self {
            separator,
            requests,
            source: None,
        }
    }

    fn capture_source(&mut self, media: &File, song: &SongId) {
        let source = media
            .metadata()
            .and_then(|version| Ok((media.try_clone()?, version)));
        self.source = match source {
            Ok(source) => Some(source),
            Err(error) => {
                warn!(song_id = song.as_str(), %error, "could not identify source for audio switching");
                None
            }
        };
    }

    pub(crate) fn separator(&self) -> Arc<Separator> {
        Arc::clone(&self.separator)
    }

    fn select(
        &self,
        player: &mut MpvPlayer,
        mode: WireAudioMode,
    ) -> io::Result<Option<SourceVersion>> {
        match mode {
            WireAudioMode::Original => player.select_audio(None).map(|()| None),
            WireAudioMode::Instrumental => {
                let (source, version) = self.source.as_ref().ok_or(io::ErrorKind::NotFound)?;
                if !Separator::same_source(version, &source.metadata()?) {
                    return Err(io::Error::other("the loaded source changed"));
                }
                let path = self.separator.prepared_path(version);
                if !path.try_exists()? {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        "instrumental does not match the loaded source",
                    ));
                }
                let version = SourceVersion::from(&std::fs::metadata(&path)?);
                player.select_audio(Some(&path))?;
                match std::fs::metadata(&path) {
                    Ok(metadata) if SourceVersion::from(&metadata) == version => Ok(Some(version)),
                    Ok(_) => {
                        warn!("instrumental changed while switching audio");
                        Ok(None)
                    }
                    Err(error) => {
                        warn!(%error, "could not recheck selected instrumental");
                        Ok(None)
                    }
                }
            }
        }
    }
}

fn service_audio(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    desired: &watch::Receiver<Desired>,
    input: &mut AudioInput,
    leveling: &mut Leveling,
) -> bool {
    let Ok(request) = input.requests.try_recv() else {
        return true;
    };
    let track = desired.borrow().track.clone();
    let Some(track) = track.filter(|track| {
        track.token == request.token && player.active_token() == Some(request.token)
    }) else {
        debug!(
            play_token = request.token.get(),
            "discarding stale audio request"
        );
        return true;
    };
    let result = input.select(player, request.mode);
    if let Ok(version) = &result {
        leveling.selected(request.mode, *version);
    }
    if let Err(error) = &result {
        warn!(play_token = request.token.get(), song_id = track.song.as_str(), %error, "audio switch failed");
    }
    actor
        .blocking_send(Message::AudioFinished(
            request.token,
            request.mode,
            result.is_ok(),
        ))
        .is_ok()
}

fn apply_tuning(
    player: &mut MpvPlayer,
    change: karaoke_core::PitchTempoChange,
    offset: Option<karaoke_core::LyricOffset>,
) -> io::Result<()> {
    player.tune(change)?;
    if let (karaoke_core::PitchTempoChange::Subtitle(choice), Some(offset)) = (change, offset) {
        player.tune(karaoke_core::PitchTempoChange::LyricOffset(choice, offset))?;
    }
    Ok(())
}

fn service_tuning(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    desired: &watch::Receiver<Desired>,
    request: TuningRequest,
) -> bool {
    let token = request.token;
    if player.active_token() != Some(token)
        || !desired.borrow().track.as_ref().is_some_and(|track| {
            track.token == token && matches!(track.mode, Mode::Playing | Mode::Paused)
        })
    {
        debug!(play_token = token.get(), "discarding stale tuning request");
        return true;
    }
    if let Err(error) = apply_tuning(
        player,
        request.change,
        request.lyric_offsets.map(|(next, _)| next),
    ) {
        warn!(play_token = token.get(), %error, "playback tuning change failed");
        // A timed-out IPC request may have changed the engine before its reply.
        if let Err(restore) = apply_tuning(
            player,
            request.previous,
            request.lyric_offsets.map(|(_, previous)| previous),
        ) {
            warn!(play_token = token.get(), %restore, "restoring playback tuning failed");
            stop_after_terminal(player);
            if actor
                .blocking_send(Message::TuningFinished(request, false))
                .is_err()
            {
                return false;
            }
            return actor
                .blocking_send(Message::PlayerObserved(PlaybackObservation::Error {
                    token,
                    reason: failure_reason(restore.kind()),
                }))
                .is_ok();
        }
        return actor
            .blocking_send(Message::TuningFinished(request, false))
            .is_ok();
    }
    actor
        .blocking_send(Message::TuningFinished(request, true))
        .is_ok()
}

fn service_seek(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    desired: &watch::Receiver<Desired>,
    request: SeekRequest,
) -> bool {
    let token = request.token;
    if player.active_token() != Some(token)
        || !desired.borrow().track.as_ref().is_some_and(|track| {
            track.token == token && matches!(track.mode, Mode::Playing | Mode::Paused)
        })
    {
        debug!(play_token = token.get(), "discarding stale seek request");
        return true;
    }
    if let Err(error) = player.seek(request.position) {
        warn!(play_token = token.get(), %error, "seek failed");
        return actor.blocking_send(Message::SeekFailed(request)).is_ok();
    }
    true
}

fn poll(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    track: &Selection,
    sources: &Sources<'_>,
    startup: &mut Startup<'_>,
) -> bool {
    if !startup.leveling.sync(player, actor) {
        return false;
    }
    let token = track.token;
    let observation = match player.poll_event(POLL_INTERVAL) {
        Ok(Some(PlayerEvent::Loaded(token))) => {
            return loaded(player, actor, (track, token), sources, startup);
        }
        Ok(Some(PlayerEvent::Duration { token, length })) if startup.seeks_enabled => {
            return actor
                .blocking_send(Message::SeekDuration(token, length))
                .is_ok();
        }
        Ok(None | Some(PlayerEvent::Duration { .. })) => return true,
        Ok(Some(PlayerEvent::Position { token, elapsed })) => {
            PlaybackObservation::Position { token, elapsed }
        }
        Ok(Some(PlayerEvent::Ended(token))) => {
            stop_after_terminal(player);
            PlaybackObservation::Ended(token)
        }
        Ok(Some(PlayerEvent::SkipRequested(token))) => {
            debug!(
                play_token = token.get(),
                "host skipped from the playback window"
            );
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

fn startup_audio(
    input: Option<&AudioInput>,
    player: &mut MpvPlayer,
    track: &Selection,
) -> (WireAudioMode, Option<SourceVersion>) {
    let result = input
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotConnected))
        .and_then(|input| input.select(player, WireAudioMode::Instrumental));
    match result {
        Ok(version) => (WireAudioMode::Instrumental, version),
        Err(error) => {
            warn!(play_token = track.token.get(), song_id = track.song.as_str(), %error, "starting playback with original audio");
            (WireAudioMode::Original, None)
        }
    }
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

fn loaded(
    player: &mut MpvPlayer,
    actor: &mpsc::Sender<Message>,
    (track, token): (&Selection, PlayToken),
    sources: &Sources<'_>,
    startup: &mut Startup<'_>,
) -> bool {
    // mpv starts paused. Settle audio and tuning before allowing playback.
    startup.leveling.ready(player);
    let mode = (track.mode == Mode::LoadingInstrumental)
        .then(|| startup_audio(sources.audio.as_ref(), player, track));
    if let Some((mode, version)) = mode {
        startup.leveling.selected(mode, version);
    }
    if let Err(error) = startup.finish(player, token) {
        return report_failure(player, actor, Some(track), &Failure::from(error));
    }
    if let Some(actor) = startup.subtitle_actor
        && let Err(error) = subtitles::restore(player, actor, token, (sources.store, &track.song))
    {
        return report_failure(player, actor, Some(track), &Failure::from(error));
    }
    let message = if let Some((mode, _)) = mode {
        Message::StartupAudioLoaded(token, mode)
    } else {
        Message::PlayerObserved(PlaybackObservation::Loaded(token))
    };
    actor.blocking_send(message).is_ok() && startup.leveling.sync(player, actor)
}
