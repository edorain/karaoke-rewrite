//! Deterministic test fixtures for the home karaoke system.

use std::time::Duration;

mod fake_media_store;
mod fake_player;
mod scenario;

pub use fake_media_store::FakeMediaStore;
pub use fake_player::FakePlayer;
pub use scenario::ScenarioHarness;

#[cfg(test)]
mod playback_flow_tests;
#[cfg(test)]
mod scenario_tests;

/// A manually advanced clock that starts at zero elapsed time.
#[derive(Debug, Default)]
pub struct VirtualClock {
    elapsed: Duration,
}

impl VirtualClock {
    /// Returns the elapsed virtual time.
    #[must_use]
    pub const fn now(&self) -> Duration {
        self.elapsed
    }

    /// Advances the clock by `step`, saturating at [`Duration::MAX`].
    pub const fn advance(&mut self, step: Duration) {
        self.elapsed = self.elapsed.saturating_add(step);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::VirtualClock;

    #[test]
    fn elapsed_time_changes_only_when_advanced() {
        let mut clock = VirtualClock::default();
        assert_eq!(clock.now(), Duration::ZERO, "the clock starts at zero");

        let first_step = Duration::from_millis(250);
        clock.advance(first_step);
        assert_eq!(clock.now(), first_step, "advance changes the elapsed time");
        assert_eq!(
            clock.now(),
            first_step,
            "reading the clock leaves it unchanged"
        );

        clock.advance(Duration::from_millis(750));
        assert_eq!(
            clock.now(),
            Duration::from_secs(1),
            "successive advances accumulate"
        );
    }

    #[test]
    fn elapsed_time_saturates_at_the_largest_duration() {
        let mut clock = VirtualClock::default();
        clock.advance(Duration::MAX);
        clock.advance(Duration::from_nanos(1));
        assert_eq!(clock.now(), Duration::MAX, "elapsed time never wraps");
    }
}
