use proptest::{prelude::*, test_runner::RngSeed};

use super::{command, context, enqueue, idle, loaded, token};
use crate::{Command, PitchTempoChange, PlayToken, Rejection, Role, SubtitleChoice, apply};

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x5355_4254),
        ..ProptestConfig::default()
    })]

    #[test]
    fn subtitle_selection_requires_an_active_generation_for_both_roles(
        host in any::<bool>(),
        fresh in any::<bool>(),
        phase in 0_u8..3,
        track in any::<u32>(),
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
        let selection = Command::Tune(target, PitchTempoChange::Subtitle(SubtitleChoice::new(track)));
        match apply(&state, selection, &context(role, 2)) {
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

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x4c59_5249),
        ..ProptestConfig::default()
    })]

    #[test]
    fn lyric_timing_requires_an_active_generation_for_both_roles(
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
        let offset = crate::LyricOffset::new(steps.saturating_mul(50)).unwrap();
        let selection = Command::Tune(target, PitchTempoChange::LyricOffset(SubtitleChoice::new(1), offset));
        match apply(&state, selection, &context(role, 2)) {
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

#[test]
fn lyric_retrieval_allows_both_roles_only_during_the_current_active_load() {
    let loading = enqueue(&idle(), 1);
    let generation = token(&loading);
    let playing = loaded(&loading);
    let paused = command(&playing, Command::Pause, Role::Guest);
    for role in [Role::Host, Role::Guest] {
        for state in [&playing, &paused] {
            let applied = apply(
                state,
                Command::RetrieveLyrics(generation),
                &context(role, 2),
            )
            .unwrap();
            assert_eq!(&applied.state, state);
            assert_eq!(applied.events, Vec::new());
            assert_eq!(
                apply(
                    state,
                    Command::RetrieveLyrics(PlayToken::new(0)),
                    &context(role, 2)
                ),
                Err(Rejection::StalePlayback)
            );
        }
        assert_eq!(
            apply(
                &loading,
                Command::RetrieveLyrics(generation),
                &context(role, 2)
            ),
            Err(Rejection::InvalidPlaybackState)
        );
    }
}
