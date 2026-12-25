use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use crate::{
    ClientId, Command, Ctx, DisplayName, EntryId, Event, PlayToken, Playback, PlaybackFailure,
    PlaybackObservation, Role, SongId, State, Volume, apply, apply_player_event,
};

mod properties;
mod subtitles;
mod table;
mod tuning;
mod undo_skip;
mod video_timing;

const SINGER: ClientId = ClientId::new(1);

fn song() -> SongId {
    SongId::new("song.mp4".to_owned()).expect("valid relative path")
}

fn idle() -> State {
    State::new(
        BTreeSet::from([song()]),
        BTreeMap::from([(SINGER, DisplayName::new("Singer".to_owned()))]),
    )
}

const fn context(role: Role, next_id: u64) -> Ctx {
    Ctx {
        client: SINGER,
        role,
        entry_id: Some(EntryId::new(next_id)),
    }
}

fn command(state: &State, command: Command, role: Role) -> State {
    apply(state, command, &context(role, 99))
        .expect("control is accepted")
        .state
}

fn enqueue(state: &State, id: u64) -> State {
    apply(
        state,
        Command::AddToQueue(song()),
        &context(Role::Guest, id),
    )
    .expect("queue request is accepted")
    .state
}

fn token(state: &State) -> PlayToken {
    state.current().expect("an entry is current").play_token
}

fn observe(state: &State, event: PlaybackObservation) -> State {
    apply_player_event(state, event)
        .expect("player observation is evaluated")
        .state
}

fn loaded(state: &State) -> State {
    observe(state, PlaybackObservation::Loaded(token(state)))
}

#[test]
fn consecutive_errors_advance_in_order_and_last_error_is_still_reported() {
    let state = enqueue(&enqueue(&enqueue(&idle(), 1), 2), 3);
    let mut state = loaded(&state);
    for next in [Some(EntryId::new(2)), Some(EntryId::new(3)), None] {
        let failed = token(&state);
        let applied = apply_player_event(
            &state,
            PlaybackObservation::Error {
                token: failed,
                reason: PlaybackFailure::EngineExited,
            },
        )
        .expect("matching error advances playback");
        assert_eq!(
            applied.events.first(),
            Some(&Event::PlaybackFailed {
                token: failed,
                reason: PlaybackFailure::EngineExited,
            }),
            "the error is reported before selecting what comes next"
        );
        assert_eq!(
            applied.state.current().map(|current| current.entry.id),
            next,
            "advance selects the pending head"
        );
        assert_eq!(
            Some(applied.state.revision().get()),
            state.revision().get().checked_add(1),
            "error and advance share one revision"
        );
        state = applied.state;
    }
    assert_eq!(
        state.playback(),
        &Playback::Idle,
        "the last error leaves the player idle"
    );
    let restarted = enqueue(&state, 4);
    assert_eq!(
        restarted.current().map(|current| current.entry.id),
        Some(EntryId::new(4)),
        "adding a new song while idle starts another load"
    );
}

#[test]
fn restart_uses_a_fresh_token_and_waits_to_start_from_zero() {
    let initial = enqueue(&enqueue(&idle(), 1), 2);
    let playing = observe(
        &loaded(&initial),
        PlaybackObservation::Position {
            token: token(&initial),
            elapsed: Duration::from_secs(8),
        },
    );
    let paused = command(&playing, Command::Pause, Role::Guest);
    for state in [&initial, &playing, &paused] {
        let refreshed = command(state, Command::Restart, Role::Guest);
        assert!(
            matches!(refreshed.playback(), Playback::Loading(_)),
            "every active state reloads"
        );
        assert_eq!(
            refreshed.current().map(|current| current.entry.id),
            Some(EntryId::new(1)),
            "restart retains the current request"
        );
        assert_eq!(
            refreshed.pending(),
            state.pending(),
            "restart preserves the pending queue"
        );
        assert!(
            token(&refreshed) > token(state),
            "restart uses a fresh generation"
        );
        assert_eq!(
            observe(&refreshed, PlaybackObservation::Ended(token(state))),
            refreshed,
            "an old Ended cannot advance the queue"
        );
        let resumed = loaded(&refreshed);
        assert_eq!(
            resumed.playback().position(),
            Some(Duration::ZERO),
            "the new load starts at zero"
        );
    }
}

#[test]
fn skip_advances_once_in_each_active_state() {
    let initial = enqueue(&enqueue(&enqueue(&idle(), 1), 2), 3);
    let playing = loaded(&initial);
    let paused = command(&playing, Command::Pause, Role::Host);
    for state in [&initial, &playing, &paused] {
        let next = command(state, Command::Skip, Role::Host);
        assert_eq!(
            next.current().map(|current| current.entry.id),
            Some(EntryId::new(2)),
            "skip promotes exactly the pending head"
        );
        assert_eq!(
            observe(&next, PlaybackObservation::Ended(token(state))),
            next,
            "a stale end is ignored after skip"
        );
        assert_eq!(
            next.pending().first().map(|entry| entry.id),
            Some(EntryId::new(3)),
            "later entries are retained"
        );
    }
}

#[test]
fn volume_and_position_are_shared_and_equal_values_are_noops() {
    let volume = Volume::new(55).expect("valid volume");
    let state = command(&idle(), Command::SetVolume(volume), Role::Guest);
    let state = enqueue(&state, 1);
    assert_eq!(
        state.volume(),
        Some(volume),
        "the idle assignment is retained for the first load"
    );
    let playing = loaded(&state);
    let paused = command(&playing, Command::Pause, Role::Host);
    let position = PlaybackObservation::Position {
        token: token(&paused),
        elapsed: Duration::from_secs(3),
    };
    let updated = observe(&paused, position);
    assert_eq!(
        updated.playback().position(),
        Some(Duration::from_secs(3)),
        "a position observation while paused is retained"
    );
    assert_eq!(
        observe(&updated, position),
        updated,
        "an equal position is ignored"
    );
    let resumed = command(&updated, Command::Resume, Role::Guest);
    assert_eq!(
        resumed.playback().position(),
        updated.playback().position(),
        "resume preserves the last position"
    );
    let unchanged = apply(
        &resumed,
        Command::SetVolume(volume),
        &context(Role::Host, 3),
    )
    .expect("equal assignment succeeds");
    assert_eq!(
        unchanged.state, resumed,
        "equal volume leaves the revision unchanged"
    );
    assert!(
        unchanged.events.is_empty(),
        "equal volume causes no engine action"
    );
}

#[test]
fn clearing_pending_entries_while_paused_preserves_playback() {
    let state = loaded(&enqueue(&enqueue(&idle(), 1), 2));
    let paused = command(&state, Command::Pause, Role::Guest);
    let cleared = command(&paused, Command::ClearQueue, Role::Host);
    assert_eq!(
        cleared.playback(),
        paused.playback(),
        "clear preserves the paused request and its generation"
    );
    assert!(
        cleared.pending().is_empty(),
        "clear removes the other requests"
    );
}
