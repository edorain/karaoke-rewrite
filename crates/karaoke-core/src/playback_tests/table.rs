use std::time::Duration;

use crate::{
    Applied, Command, DisplayName, Playback, PlaybackFailure, PlaybackObservation, Rejection, Role,
    State, Volume, apply, apply_player_event,
};

use super::{command, context, enqueue, idle, loaded, song, token};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Idle,
    Loading,
    Playing,
    Paused,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Expected {
    Rejected,
    Unchanged,
    Changed(Phase),
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Add,
    Skip,
    Restart,
    Pause,
    Resume,
    Volume,
    Loaded,
    Ended,
    Error,
    Position,
    Rename,
    Clear,
}

fn phase(state: &State) -> Phase {
    match state.playback() {
        Playback::Idle => Phase::Idle,
        Playback::Loading(_) => Phase::Loading,
        Playback::Playing { .. } => Phase::Playing,
        Playback::Paused { .. } => Phase::Paused,
    }
}

fn run(state: &State, input: Input, role: Role) -> Result<Applied, Rejection> {
    let token = state
        .current()
        .map_or(crate::PlayToken::new(1), |current| current.play_token);
    let command = match input {
        Input::Add => Command::AddToQueue(song()),
        Input::Skip => Command::Skip,
        Input::Restart => Command::Restart,
        Input::Pause => Command::Pause,
        Input::Resume => Command::Resume,
        Input::Volume => Command::SetVolume(Volume::new(33).expect("valid volume")),
        Input::Loaded => return apply_player_event(state, PlaybackObservation::Loaded(token)),
        Input::Ended => return apply_player_event(state, PlaybackObservation::Ended(token)),
        Input::Error => {
            return apply_player_event(
                state,
                PlaybackObservation::Error {
                    token,
                    reason: PlaybackFailure::EngineExited,
                },
            );
        }
        Input::Position => {
            return apply_player_event(
                state,
                PlaybackObservation::Position {
                    token,
                    elapsed: Duration::from_secs(1),
                },
            );
        }
        Input::Rename => Command::RenameSelf(DisplayName::new("New name".to_owned())),
        Input::Clear => Command::ClearQueue,
    };
    apply(state, command, &context(role, 10))
}

fn check_cell(input: Input, state: &State, role: Role, expected: Expected) {
    let outcome = run(state, input, role);
    match expected {
        Expected::Rejected => assert_eq!(
            outcome,
            Err(Rejection::InvalidPlaybackState),
            "{input:?} in {:?} as {role:?}",
            phase(state)
        ),
        Expected::Unchanged => {
            let applied = outcome.expect("no-op is accepted");
            assert_eq!(
                &applied.state,
                state,
                "{input:?} in {:?} is unchanged",
                phase(state)
            );
            assert!(
                applied.events.is_empty(),
                "{input:?} in {:?} emits no events",
                phase(state)
            );
        }
        Expected::Changed(expected_phase) => {
            let applied = outcome.expect("transition is accepted");
            assert_eq!(
                phase(&applied.state),
                expected_phase,
                "{input:?} in {:?} as {role:?}",
                phase(state)
            );
            assert_eq!(
                Some(applied.state.revision().get()),
                state.revision().get().checked_add(1),
                "changed state increments once"
            );
            assert!(!applied.events.is_empty(), "a change emits an event");
        }
    }
}

#[test]
fn transition_table_covers_each_playback_state_for_both_roles() {
    use Expected::{Changed as C, Rejected as R, Unchanged as U};
    use Phase::{Idle as I, Loading as L, Paused as A, Playing as P};

    let idle = idle();
    let loading = enqueue(&enqueue(&idle, 1), 2);
    let playing = loaded(&loading);
    let paused = command(&playing, Command::Pause, Role::Guest);
    let states = [&idle, &loading, &playing, &paused];
    let table = [
        (Input::Add, [C(L), C(L), C(P), C(A)]),
        (Input::Skip, [R, C(L), C(L), C(L)]),
        (Input::Restart, [R, C(L), C(L), C(L)]),
        (Input::Pause, [R, R, C(A), U]),
        (Input::Resume, [R, R, U, C(P)]),
        (Input::Volume, [C(I), C(L), C(P), C(A)]),
        (Input::Loaded, [U, C(P), U, U]),
        (Input::Ended, [U, C(L), C(L), C(L)]),
        (Input::Error, [U, C(L), C(L), C(L)]),
        (Input::Position, [U, U, C(P), C(A)]),
        (Input::Rename, [C(I), C(L), C(P), C(A)]),
    ];
    for (input, row) in table {
        for (state, expected) in states.into_iter().zip(row) {
            for role in [Role::Host, Role::Guest] {
                check_cell(input, state, role, expected);
            }
        }
    }
    for (state, expected) in states.into_iter().zip([U, C(L), C(P), C(A)]) {
        check_cell(Input::Clear, state, Role::Host, expected);
    }
}

#[test]
fn each_stale_callback_is_ignored_in_every_playback_state() {
    let idle = idle();
    let first = enqueue(&enqueue(&idle, 1), 2);
    let loading = command(&first, Command::Skip, Role::Host);
    let playing = loaded(&loading);
    let paused = command(&playing, Command::Pause, Role::Host);
    let old = token(&first);
    let stale = [
        PlaybackObservation::Loaded(old),
        PlaybackObservation::Ended(old),
        PlaybackObservation::Error {
            token: old,
            reason: PlaybackFailure::EngineExited,
        },
        PlaybackObservation::Position {
            token: old,
            elapsed: Duration::from_secs(1),
        },
    ];
    for state in [&idle, &loading, &playing, &paused] {
        for callback in stale {
            let ignored = apply_player_event(state, callback).expect("stale callback is ignored");
            assert_eq!(
                &ignored.state,
                state,
                "{callback:?} leaves {:?} intact",
                phase(state)
            );
            assert!(ignored.events.is_empty(), "{callback:?} emits no events");
        }
    }
}
