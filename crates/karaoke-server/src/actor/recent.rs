use std::collections::VecDeque;

use karaoke_core::State;
use karaoke_protocol::{DiagnosticRecord, Diagnostics, PublicState};

const CAPACITY: usize = 128;

#[derive(Default)]
pub(super) struct Recent(VecDeque<DiagnosticRecord>);

impl Recent {
    pub(super) fn record(&mut self, entry: DiagnosticRecord) {
        if self.0.len() == CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(entry);
    }

    pub(super) fn snapshot(&self, state: &State) -> Diagnostics {
        Diagnostics {
            revision: state.revision().get(),
            state: PublicState::from(state),
            recent: self.0.iter().copied().collect(),
        }
    }
}
