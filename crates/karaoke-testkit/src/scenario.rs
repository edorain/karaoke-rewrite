use std::time::Duration;

use crate::{FakeMediaStore, FakePlayer, VirtualClock};

/// The virtual time and worker fixtures used by a scenario.
#[derive(Debug, Default)]
pub struct ScenarioHarness {
    clock: VirtualClock,
    /// Playback worker fixture.
    pub player: FakePlayer,
    /// Library worker fixture.
    pub media_store: FakeMediaStore,
}

impl ScenarioHarness {
    /// Returns the scenario clock without allowing the caller to advance it separately.
    #[must_use]
    pub const fn clock(&self) -> &VirtualClock {
        &self.clock
    }

    /// Advances the clock and the player by the same elapsed virtual time.
    pub fn advance(&mut self, step: Duration) {
        let before = self.clock.now();
        self.clock.advance(step);
        self.player.advance(self.clock.now().saturating_sub(before));
    }
}
