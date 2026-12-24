use proptest::{prelude::*, test_runner::RngSeed};

use super::{command, context, enqueue, idle, loaded, token};
use crate::{Command, PitchTempoChange, PlayToken, Rejection, Role, Semitones, Tempo, apply};

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x5455_4e45),
        ..ProptestConfig::default()
    })]

    #[test]
    fn tuning_admission_is_generation_bound_and_preserves_core_state(
        host in any::<bool>(),
        fresh in any::<bool>(),
        phase in 0_u8..3,
        pitch in -6_i8..=6,
        tempo in 75_u8..=125,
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
        for change in [
            PitchTempoChange::Pitch(Semitones::new(pitch).unwrap()),
            PitchTempoChange::Tempo(Tempo::new(tempo).unwrap()),
        ] {
            match apply(&state, Command::Tune(target, change), &context(role, 2)) {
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
}

#[test]
fn practice_loops_last_at_least_one_second_and_end_after_they_start() {
    use crate::PracticeLoop;

    assert_eq!(PracticeLoop::new(0, 999), None);
    assert_eq!(PracticeLoop::new(6_000, 5_000), None);
    assert_eq!(PracticeLoop::new(5_000, 5_000), None);
    let range = PracticeLoop::new(2_000, 3_000).unwrap();
    assert_eq!((range.start_ms(), range.end_ms()), (2_000, 3_000));
}
