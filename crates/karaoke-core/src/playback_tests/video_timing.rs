use proptest::{prelude::*, test_runner::RngSeed};

use super::{command, context, enqueue, idle, loaded, token};
use crate::{Command, PitchTempoChange, PlayToken, Rejection, Role, VideoOffset, apply};

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x5649_4445),
        ..ProptestConfig::default()
    })]

    #[test]
    fn video_offsets_are_generation_bound_and_preserve_core_state(
        host in any::<bool>(),
        fresh in any::<bool>(),
        phase in 0_u8..3,
        steps in -40_i16..=40,
    ) {
        let loading = enqueue(&idle(), 1);
        let generation = token(&loading);
        let state = match phase {
            0 => loading,
            1 => loaded(&loading),
            _ => command(&loaded(&loading), Command::Pause, Role::Guest),
        };
        let role = if host { Role::Host } else { Role::Guest };
        let target = if fresh { generation } else { PlayToken::new(0) };
        let offset = VideoOffset::new(steps.saturating_mul(50)).unwrap();
        match apply(&state, Command::Tune(target, PitchTempoChange::VideoOffset(offset)), &context(role, 2)) {
            Ok(applied) => {
                prop_assert!(fresh && phase != 0);
                prop_assert_eq!(&applied.state, &state);
                prop_assert!(applied.events.is_empty());
            }
            Err(reason) => {
                prop_assert!(!fresh || phase == 0);
                prop_assert_eq!(reason, if fresh { Rejection::InvalidPlaybackState } else { Rejection::StalePlayback });
            }
        }
    }
}
