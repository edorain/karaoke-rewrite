use std::time::Duration;

use proptest::{
    prelude::{ProptestConfig, any, prop, prop_assert, prop_assert_eq, proptest},
    test_runner::RngSeed,
};

use crate::{
    Command, EntryId, PlayToken, Playback, PlaybackFailure, PlaybackObservation, Role, apply,
    apply_player_event,
};

use super::{command, context, enqueue, idle, song, token};

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x504c_4159),
        ..ProptestConfig::default()
    })]

    #[test]
    fn advancement_keeps_fifo_order_and_late_ends_do_not_repeat_it(
        skips in prop::collection::vec(any::<bool>(), 1..32),
    ) {
        let mut state = idle();
        for (id, _) in (1_u64..).zip(&skips) {
            state = enqueue(&state, id);
        }

        for (id, skip) in (1_u64..).zip(skips) {
            prop_assert_eq!(state.current().map(|current| current.entry.id), Some(EntryId::new(id)));
            let previous = token(&state);
            let ended = PlaybackObservation::Ended(previous);
            state = if skip {
                command(&state, Command::Skip, Role::Guest)
            } else {
                apply_player_event(&state, ended).expect("matching end is applied").state
            };
            let ignored = apply_player_event(&state, ended).expect("late end is ignored");
            prop_assert_eq!(&ignored.state, &state);
            prop_assert!(ignored.events.is_empty());
        }
        prop_assert_eq!(state.playback(), &Playback::Idle);
        prop_assert!(state.pending().is_empty());
    }

    #[test]
    fn mixed_controls_and_callbacks_preserve_playback_invariants(
        inputs in prop::collection::vec((0_u8..9, any::<bool>()), 1..96),
    ) {
        let mut state = idle();
        let mut last_generation = PlayToken::new(0);
        for (id, (input, fresh)) in (1_u64..).zip(inputs) {
            let current_token = state.current().map(|entry| entry.play_token);
            let callback_token = current_token.filter(|_| fresh).unwrap_or(PlayToken::new(0));
            let guest = &context(Role::Guest, id);
            let result = match input {
                0 => apply(&state, Command::AddToQueue(song()), guest),
                1 => apply(&state, Command::Skip, guest),
                2 => apply(&state, Command::Restart, guest),
                3 => apply(&state, Command::Pause, guest),
                4 => apply(&state, Command::Resume, guest),
                5 => apply_player_event(&state, PlaybackObservation::Loaded(callback_token)),
                6 => apply_player_event(&state, PlaybackObservation::Ended(callback_token)),
                7 => apply_player_event(&state, PlaybackObservation::Error { token: callback_token, reason: PlaybackFailure::EngineExited }),
                _ => apply_player_event(&state, PlaybackObservation::Position { token: callback_token, elapsed: Duration::from_secs(id) }),
            };
            if let Ok(applied) = result {
                if input >= 5 && Some(callback_token) != current_token {
                    prop_assert_eq!(&applied.state, &state);
                    prop_assert!(applied.events.is_empty());
                }
                state = applied.state;
            }
            match state.playback() {
                Playback::Idle => {
                    prop_assert!(state.current().is_none());
                    prop_assert!(state.pending().is_empty());
                }
                Playback::Loading(current) | Playback::Playing { current, .. } | Playback::Paused { current, .. } => {
                    prop_assert_eq!(state.current(), Some(current));
                    prop_assert!(state.pending().iter().all(|entry| entry.id != current.entry.id));
                    if Some(current.play_token) != current_token {
                        prop_assert!(current.play_token > last_generation);
                        last_generation = current.play_token;
                    }
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x5345_454b),
        ..ProptestConfig::default()
    })]

    #[test]
    fn seek_admission_preserves_state_and_requires_host_current_generation(
        host in any::<bool>(),
        fresh in any::<bool>(),
        paused in any::<bool>(),
    ) {
        use crate::Rejection;

        let loading = enqueue(&idle(), 1);
        let generation = token(&loading);
        let loaded = apply_player_event(&loading, PlaybackObservation::Loaded(generation)).unwrap().state;
        let state = if paused { command(&loaded, Command::Pause, Role::Host) } else { loaded };
        let role = if host { Role::Host } else { Role::Guest };
        let target = if fresh { generation } else { PlayToken::new(0) };
        match apply(&state, Command::Seek(target), &context(role, 2)) {
            Ok(applied) => {
                prop_assert!(host && fresh);
                prop_assert_eq!(applied.state, state);
                prop_assert!(applied.events.is_empty());
            }
            Err(reason) => {
                prop_assert!(!host || !fresh);
                prop_assert_eq!(reason, if host { Rejection::StalePlayback } else { Rejection::Forbidden });
            }
        }
    }
}
