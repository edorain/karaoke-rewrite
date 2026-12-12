use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use karaoke_core::{PlayToken, Volume};
use karaoke_player::{Player, PlayerCaps, PlayerEvent};

/// A player that reads configured durations and advances with injected time.
#[derive(Debug, Default)]
pub struct FakePlayer {
    durations: BTreeMap<PathBuf, Duration>,
    track: Option<Track>,
    volume: Option<Volume>,
    events: VecDeque<PlayerEvent>,
}

#[derive(Debug)]
struct Track {
    token: PlayToken,
    duration: Duration,
    elapsed: Duration,
    activity: Activity,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Activity {
    Ready,
    Playing,
    Paused,
}

impl FakePlayer {
    /// Sets the duration that a future load of this path will use.
    pub fn set_duration(&mut self, path: PathBuf, duration: Duration) {
        self.durations.insert(path, duration);
    }

    /// Returns the currently configured volume, if it has been set.
    #[must_use]
    pub const fn volume(&self) -> Option<Volume> {
        self.volume
    }

    /// Returns the oldest queued observation with its original generation.
    pub fn next_event(&mut self) -> Option<PlayerEvent> {
        self.events.pop_front()
    }

    /// Ends the active load and reports its failure.
    pub fn fail_active(&mut self, kind: io::ErrorKind) {
        if let Some(track) = self.track.take() {
            self.events.push_back(PlayerEvent::Error {
                token: track.token,
                kind,
            });
        }
    }

    /// Moves a playing source forward by the supplied virtual duration.
    ///
    /// Emits at most one position or end observation for the step.
    pub fn advance(&mut self, step: Duration) {
        let Some(track) = self.track.as_mut() else {
            return;
        };
        if track.activity != Activity::Playing || step.is_zero() {
            return;
        }
        let elapsed = track.elapsed.saturating_add(step);
        let token = track.token;
        if elapsed >= track.duration {
            self.track = None;
            self.events.push_back(PlayerEvent::Ended(token));
        } else {
            track.elapsed = elapsed;
            self.events
                .push_back(PlayerEvent::Position { token, elapsed });
        }
    }

    fn change_activity(&mut self, from: Activity, to: Activity) -> io::Result<()> {
        let track = self
            .track
            .as_mut()
            .filter(|track| track.activity == from)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "unexpected playback state")
            })?;
        track.activity = to;
        Ok(())
    }
}

impl Player for FakePlayer {
    fn capabilities(&self) -> PlayerCaps {
        PlayerCaps::default()
    }

    fn load(&mut self, source: &Path, token: PlayToken) -> io::Result<()> {
        self.track = self.durations.get(source).map(|&duration| Track {
            token,
            duration,
            elapsed: Duration::ZERO,
            activity: Activity::Ready,
        });
        let event = if self.track.is_some() {
            PlayerEvent::Loaded(token)
        } else {
            PlayerEvent::Error {
                token,
                kind: io::ErrorKind::NotFound,
            }
        };
        self.events.push_back(event);
        Ok(())
    }

    fn play(&mut self) -> io::Result<()> {
        self.change_activity(Activity::Ready, Activity::Playing)
    }

    fn pause(&mut self) -> io::Result<()> {
        self.change_activity(Activity::Playing, Activity::Paused)
    }

    fn resume(&mut self) -> io::Result<()> {
        self.change_activity(Activity::Paused, Activity::Playing)
    }

    fn seek(&mut self, elapsed: Duration) -> io::Result<()> {
        let track = self
            .track
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no source loaded"))?;
        track.elapsed = elapsed.min(track.duration);
        Ok(())
    }

    fn set_volume(&mut self, volume: Volume) -> io::Result<()> {
        self.volume = Some(volume);
        Ok(())
    }

    fn stop(&mut self) -> io::Result<()> {
        self.track = None;
        Ok(())
    }
}
