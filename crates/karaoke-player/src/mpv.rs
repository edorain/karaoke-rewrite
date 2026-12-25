use std::{
    collections::{BTreeSet, VecDeque},
    fs::File,
    io,
    os::{fd::OwnedFd, unix::net::UnixStream as SocketPair},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use karaoke_core::{PlayToken, Volume};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::UnixStream,
    process::{Child, Command},
    runtime::Handle,
    time::{Instant, timeout},
};

use crate::{Player, PlayerCaps, PlayerEvent};

mod audio;
mod events;
mod loudness;
mod subtitles;
mod tuning;
mod window;
use audio::AudioTracks;
use events::IpcEvents;
pub use subtitles::SubtitleTrack;

#[cfg(test)]
mod tests;

const IPC_LIMIT: usize = 32 * 1024;
const IPC_WRITE_LIMIT: Duration = Duration::from_millis(500);
const STARTUP_LIMIT: Duration = Duration::from_secs(10);
const GRACEFUL_STOP: Duration = Duration::from_millis(250);
const FORCE_STOP: Duration = Duration::from_secs(2);
const SKIP_MESSAGE: &str = "karaoke-skip";

/// Video and audio outputs to use on the host.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MpvOutput {
    /// Play fullscreen using the host's display and audio devices.
    #[default]
    Fullscreen,
    /// Decode to null video and audio outputs for an engine smoke test.
    Headless,
}

/// Configuration for a supervised mpv process.
#[derive(Clone, Debug)]
pub struct MpvOptions {
    /// Executable path or name to search for on PATH.
    pub executable: PathBuf,
    /// Video and audio output mode.
    pub output: MpvOutput,
    /// Optional display output name for fullscreen playback.
    pub fullscreen_screen: Option<String>,
}

impl Default for MpvOptions {
    fn default() -> Self {
        Self {
            executable: PathBuf::from("mpv"),
            output: MpvOutput::Fullscreen,
            fullscreen_screen: None,
        }
    }
}

/// Blocking player facade for a dedicated worker, backed by Tokio subprocess supervision.
///
/// Each generation has its own subprocess and private IPC stream. The worker
/// must run outside Tokio's async task threads because control methods block.
#[derive(Debug)]
pub struct MpvPlayer {
    runtime: Handle,
    options: MpvOptions,
    active: Option<Engine>,
    idle: Option<Engine>,
    volume: Option<Volume>,
}

impl MpvPlayer {
    /// Configures the player without starting a subprocess.
    #[must_use]
    pub const fn new(runtime: Handle, options: MpvOptions) -> Self {
        Self {
            runtime,
            options,
            active: None,
            idle: None,
            volume: None,
        }
    }

    /// Loads a descriptor already opened by the media store.
    ///
    /// mpv gets the descriptor on stdin and cannot reopen the original path
    /// by name. The preceding generation is terminated first.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the old generation cannot stop or the new
    /// subprocess or its private IPC stream cannot start.
    pub fn load_file(&mut self, media: File, token: PlayToken) -> io::Result<()> {
        self.stop()?;
        let engine = self.runtime.block_on(Engine::start(
            &self.options,
            Some(media),
            token,
            self.volume,
        ))?;
        self.active = Some(engine);
        Ok(())
    }

    /// Returns the generation owned by the running subprocess, if present.
    #[must_use]
    pub fn active_token(&self) -> Option<PlayToken> {
        self.active.as_ref().map(|engine| engine.token)
    }

    /// Sets the application's QR drawing in the video OSD, or removes it.
    ///
    /// # Errors
    /// Returns an error if the current engine cannot apply the overlay.
    pub fn set_join_qr(&mut self, drawing: Option<&str>) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        self.runtime
            .block_on(engine.exchange(qr_command(drawing)))?;
        Ok(())
    }

    /// Draws a room notice over the current song, or removes it.
    ///
    /// The notice uses its own overlay slot beside the join QR and exit prompt.
    ///
    /// # Errors
    /// Returns an error if no song is loaded or mpv rejects the overlay.
    pub fn set_notice(&mut self, drawing: Option<&str>) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        self.runtime
            .block_on(engine.exchange(notice_command(drawing)))?;
        Ok(())
    }

    /// Presents the idle join screen using a supervised, paused background.
    /// It has no active song generation and is stopped before loading a song.
    /// # Errors
    /// Returns an error if the background or its overlay cannot be loaded.
    pub fn show_idle(&mut self, drawing: &str) -> io::Result<()> {
        self.stop()?;
        let idle = self.runtime.block_on(async {
            let mut engine = Engine::start(&self.options, None, PlayToken::new(0), None).await?;
            if let Err(error) = engine.present_idle(drawing).await {
                engine.stop().await?;
                return Err(error);
            }
            Ok::<_, io::Error>(engine)
        })?;
        self.idle = Some(idle);
        Ok(())
    }

    /// Reads at most one observation, waiting up to the supplied interval.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the process exits, IPC fails, or the load
    /// deadline expires before mpv reports a ready file.
    pub fn poll_event(&mut self, interval: Duration) -> io::Result<Option<PlayerEvent>> {
        let Some(engine) = self.active.as_mut() else {
            return Ok(None);
        };
        self.runtime.block_on(engine.poll_event(interval))
    }

    /// Returns whether the idle TV window is currently supervised.
    #[must_use]
    pub const fn has_idle_display(&self) -> bool {
        self.idle.is_some()
    }

    /// Services local exit controls, including the idle window's IPC.
    /// # Errors
    /// Returns an I/O error if the current window cannot communicate with mpv.
    pub fn exit_requested(&mut self, interval: Duration) -> io::Result<bool> {
        if let Some(engine) = self.idle.as_mut() {
            self.runtime.block_on(async {
                engine.poll_event(interval).await?;
                engine.service_exit().await
            })
        } else if let Some(engine) = self.active.as_mut() {
            self.runtime.block_on(engine.service_exit())
        } else {
            Ok(false)
        }
    }

    /// Selects an audio-only cache file, or restores the original audio.
    ///
    /// # Errors
    /// Returns an error if mpv cannot attach or select the requested audio.
    pub fn select_audio(&mut self, instrumental: Option<&Path>) -> io::Result<()> {
        let engine = self
            .active
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "no mpv process"))?;
        self.runtime.block_on(engine.select_audio(instrumental))
    }

    fn send(&mut self, command: Value) -> io::Result<()> {
        let engine = self
            .active
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "no mpv process"))?;
        self.runtime.block_on(engine.send(command))
    }
}

impl Player for MpvPlayer {
    fn capabilities(&self) -> PlayerCaps {
        BTreeSet::from([
            crate::PlayerCapability::Pitch,
            crate::PlayerCapability::Tempo,
            crate::PlayerCapability::AudioDelay,
            crate::PlayerCapability::Subtitles,
        ])
    }

    fn load(&mut self, source: &Path, token: PlayToken) -> io::Result<()> {
        self.load_file(File::open(source)?, token)
    }

    fn play(&mut self) -> io::Result<()> {
        self.send(json!(["set_property", "pause", false]))
    }

    fn pause(&mut self) -> io::Result<()> {
        self.send(json!(["set_property", "pause", true]))
    }

    fn resume(&mut self) -> io::Result<()> {
        self.play()
    }

    fn seek(&mut self, elapsed: Duration) -> io::Result<()> {
        let engine = self.active.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        self.runtime.block_on(engine.exchange(json!([
            "seek",
            elapsed.as_secs_f64(),
            "absolute+exact"
        ])))?;
        Ok(())
    }

    fn set_volume(&mut self, volume: Volume) -> io::Result<()> {
        if self.active.is_some() {
            self.send(json!(["set_property", "volume", volume.get()]))?;
        }
        self.volume = Some(volume);
        Ok(())
    }

    fn stop(&mut self) -> io::Result<()> {
        if let Some(idle) = self.idle.take() {
            self.runtime.block_on(idle.stop())?;
        }
        self.active
            .take()
            .map_or(Ok(()), |engine| self.runtime.block_on(engine.stop()))
    }
}

#[derive(Debug)]
struct Engine {
    child: Child,
    ipc: BufReader<UnixStream>,
    partial: Vec<u8>,
    events: IpcEvents,
    token: PlayToken,
    request: u64,
    started: Instant,
    audio_tracks: Option<AudioTracks>,
    subtitle_files: Vec<File>,
    pitch: karaoke_core::Semitones,
    loudness: Option<String>,
    queued: VecDeque<PlayerEvent>,
    window: window::Controls,
}

impl Engine {
    async fn start(
        options: &MpvOptions,
        media: Option<File>,
        token: PlayToken,
        volume: Option<Volume>,
    ) -> io::Result<Self> {
        let (local, remote) = SocketPair::pair()?;
        local.set_nonblocking(true)?;
        let ipc = UnixStream::from_std(local)?;
        let song = media.is_some();
        let child = spawn(options, media, remote, volume)?;
        let mut engine = Self {
            child,
            ipc: BufReader::new(ipc),
            partial: Vec::new(),
            events: IpcEvents::new(token),
            token,
            request: 0,
            started: Instant::now(),
            audio_tracks: None,
            subtitle_files: Vec::new(),
            pitch: karaoke_core::Semitones::NEUTRAL,
            loudness: None,
            queued: VecDeque::new(),
            window: if song {
                window::Controls::Playing
            } else {
                window::Controls::Idle
            },
        };
        if options.output == MpvOutput::Fullscreen
            && let Err(error) = engine.bind_exit().await
        {
            engine.stop().await?;
            return Err(error);
        }
        let load = if song {
            engine.begin_load(options.output).await
        } else {
            engine
                .send(json!([
                    "loadfile",
                    "av://lavfi:color=c=0x141321:s=1280x720:r=1",
                    "replace"
                ]))
                .await
        };
        if let Err(error) = load {
            engine.stop().await?;
            return Err(error);
        }
        Ok(engine)
    }

    async fn present_idle(&mut self, drawing: &str) -> io::Result<()> {
        loop {
            match self.poll_event(Duration::from_millis(100)).await? {
                Some(PlayerEvent::Loaded(_)) => break,
                Some(PlayerEvent::Error { kind, .. }) => return Err(kind.into()),
                Some(PlayerEvent::Ended(_)) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Some(
                    PlayerEvent::SkipRequested(_)
                    | PlayerEvent::Duration { .. }
                    | PlayerEvent::Position { .. },
                )
                | None => {}
            }
        }
        self.exchange(qr_command(Some(drawing))).await?;
        self.draw_exit_button().await
    }

    async fn begin_load(&mut self, output: MpvOutput) -> io::Result<()> {
        if output == MpvOutput::Fullscreen {
            let binding = format!("nonrepeatable script-message {SKIP_MESSAGE}");
            self.send(json!(["keybind", "ENTER", binding])).await?;
        }
        self.send(json!(["observe_property", 1_u8, "playback-time"]))
            .await?;
        self.send(json!(["observe_property", 2_u8, "duration"]))
            .await?;
        self.send(json!(["loadfile", "fd://0", "replace"])).await
    }

    async fn send(&mut self, command: Value) -> io::Result<()> {
        self.write_command(command, false).await.map(|_| ())
    }

    async fn write_command(&mut self, command: Value, await_reply: bool) -> io::Result<u64> {
        self.request = self
            .request
            .checked_add(2)
            .ok_or_else(|| io::Error::other("mpv request IDs exhausted"))?;
        // Odd IDs keep delayed replies to synchronous requests out of playback events.
        let request = self.request | u64::from(await_reply);
        let mut frame = serde_json::to_vec(&json!({"command":command,"request_id":request}))
            .map_err(io::Error::other)?;
        frame.push(b'\n');
        timeout(IPC_WRITE_LIMIT, self.ipc.get_mut().write_all(&frame))
            .await
            .map_err(|_error| {
                io::Error::new(io::ErrorKind::TimedOut, "mpv IPC write timed out")
            })??;
        Ok(request)
    }

    async fn poll_event(&mut self, interval: Duration) -> io::Result<Option<PlayerEvent>> {
        if self.child.try_wait()?.is_some() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "mpv exited"));
        }
        if !self.events.ready() && self.started.elapsed() >= STARTUP_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "mpv did not load the file",
            ));
        }
        if let Some(event) = self.queued.pop_front() {
            return Ok(Some(event));
        }
        let read = timeout(interval, read_frame(&mut self.ipc, &mut self.partial)).await;
        match read {
            Ok(Ok(frame)) => self.events.decode(&frame),
            Ok(Err(error)) => Err(error),
            Err(_elapsed) => Ok(None),
        }
    }

    async fn stop(self) -> io::Result<()> {
        let Self { mut child, ipc, .. } = self;
        drop(ipc);
        if let Ok(status) = timeout(GRACEFUL_STOP, child.wait()).await {
            status?;
            return Ok(());
        }
        timeout(FORCE_STOP, child.kill())
            .await
            .map_err(|_elapsed| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "mpv did not exit after termination",
                )
            })?
    }
}

fn spawn(
    options: &MpvOptions,
    media: Option<File>,
    remote: SocketPair,
    volume: Option<Volume>,
) -> io::Result<Child> {
    let mut command = Command::new(&options.executable);
    command.args([
        "--no-config",
        "--audio-pitch-correction=yes",
        "--terminal=no",
        "--osc=no",
        "--input-terminal=no",
        "--input-default-bindings=no",
        "--idle=yes",
        "--pause=yes",
        "--input-ipc-client=fd://1",
        "--load-scripts=no",
        "--ytdl=no",
        "--autoload-files=no",
        "--audio-file-auto=no",
        "--sub-auto=no",
        "--sub-ass-override=strip",
        "--sub-font-size=48",
        "--sub-color=#FFFFFFFF",
        "--sub-border-color=#FF000000",
        "--sub-border-size=3",
        "--sub-back-color=#D9000000",
        "--sub-shadow-offset=2",
        "--cover-art-auto=no",
        "--load-unsafe-playlists=no",
    ]);
    match options.output {
        MpvOutput::Fullscreen => {
            command.args(["--fullscreen=yes", "--input-vo-keyboard=yes"]);
            if let Some(screen) = &options.fullscreen_screen {
                command.arg(format!("--fs-screen-name={screen}"));
            }
        }
        MpvOutput::Headless => {
            command.args(["--vo=null", "--ao=null", "--input-vo-keyboard=no"]);
        }
    }
    if let Some(volume) = volume {
        command.arg(format!("--volume={}", volume.get()));
    }
    if media.is_some() {
        command.args(["--demuxer=lavf", "--demuxer-lavf-format=mov"]);
    } else {
        command.args(["--no-audio", "--stop-screensaver=always"]);
    }
    command
        .stdin(media.map_or_else(Stdio::null, Stdio::from))
        .stdout(Stdio::from(OwnedFd::from(remote)))
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
}

fn qr_command(drawing: Option<&str>) -> Value {
    drawing.map_or_else(
        || json!(["osd-overlay", 42_i32, "none", ""]),
        |data| {
            json!([
                "osd-overlay",
                42_i32,
                "ass-events",
                data,
                1280_i32,
                720_i32,
                1_i32
            ])
        },
    )
}

fn notice_command(drawing: Option<&str>) -> Value {
    drawing.map_or_else(
        || json!(["osd-overlay", 44_i32, "none", ""]),
        |data| {
            json!([
                "osd-overlay",
                44_i32,
                "ass-events",
                data,
                1280_i32,
                720_i32,
                1_i32
            ])
        },
    )
}

// Keep partial bytes across timeout cancellation. fill_buf itself is cancel safe.
async fn read_frame(
    reader: &mut BufReader<UnixStream>,
    partial: &mut Vec<u8>,
) -> io::Result<Vec<u8>> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "mpv IPC closed"));
        }
        let end = available.iter().position(|&byte| byte == b'\n');
        let count = end.map_or(available.len(), |index| index.saturating_add(1));
        if partial.len().saturating_add(count) > IPC_LIMIT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "mpv IPC frame exceeds limit",
            ));
        }
        let bytes = available
            .get(..count)
            .ok_or_else(|| io::Error::other("invalid IPC frame length"))?;
        partial.extend_from_slice(bytes);
        reader.consume(count);
        if end.is_some() {
            return Ok(std::mem::take(partial));
        }
    }
}
