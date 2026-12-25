use std::time::Duration;

use super::{command, enqueue, idle, loaded, token};
use crate::{
    Command, Ctx, EntryId, Event, PendingEntry, PlaybackObservation, Rejection, Role, State, apply,
    apply_player_event,
};

fn attempt(state: &State, role: Role) -> Result<crate::Applied, Rejection> {
    apply(
        state,
        Command::UndoSkip,
        &Ctx {
            client: super::SINGER,
            role,
            entry_id: Some(EntryId::new(99)),
        },
    )
}

fn at(state: &State, seconds: u64) -> State {
    apply_player_event(
        state,
        PlaybackObservation::Position {
            token: token(state),
            elapsed: Duration::from_secs(seconds),
        },
    )
    .expect("position is accepted")
    .state
}

#[test]
fn undo_brings_the_skipped_song_back_and_returns_the_next_one_to_the_front() {
    let queued = enqueue(&enqueue(&enqueue(&idle(), 1), 2), 3);
    let playing = at(&loaded(&queued), 42);
    let skipped = command(&playing, Command::Skip, Role::Guest);
    assert_eq!(skipped.undo_skip_position(), Some(Duration::from_secs(42)));

    let undone = attempt(&skipped, Role::Guest).expect("a guest can undo a skip");
    let current = undone.state.current().expect("the skipped song is current");
    assert_eq!(current.entry.id, EntryId::new(1));
    assert_ne!(current.play_token, token(&playing), "it is a new load");
    assert_eq!(
        undone
            .state
            .pending()
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>(),
        [EntryId::new(2), EntryId::new(3)],
        "the promoted song is next again"
    );
    let promoted = PendingEntry {
        id: EntryId::new(2),
        song: Some(super::song()),
        title: "song".to_owned(),
        singer: super::SINGER,
    };
    assert!(matches!(
        undone.events.as_slice(),
        [
            Event::EntryAdded(skipped_entry),
            Event::PlaybackLoading(loading),
            Event::EntryAdded(again),
            Event::EntryReordered { entry, after: None },
        ] if skipped_entry.id == EntryId::new(1)
            && loading.entry.id == EntryId::new(1)
            && again.id == promoted.id
            && again.singer == promoted.singer
            && *entry == EntryId::new(2)
    ));
    assert_eq!(undone.state.undo_skip_position(), None);
    assert_eq!(
        attempt(&undone.state, Role::Guest),
        Err(Rejection::InvalidPlaybackState),
        "a skip is undone at most once"
    );
}

#[test]
fn undo_after_the_last_song_resumes_from_idle() {
    let playing = at(&loaded(&enqueue(&idle(), 1)), 7);
    let skipped = command(&playing, Command::Skip, Role::Host);
    assert!(skipped.current().is_none());
    let undone = attempt(&skipped, Role::Host).expect("undo from idle");
    assert_eq!(
        undone.state.current().map(|current| current.entry.id),
        Some(EntryId::new(1))
    );
    assert_eq!(undone.state.pending(), []);
    assert!(matches!(
        undone.events.as_slice(),
        [Event::EntryAdded(_), Event::PlaybackLoading(_)]
    ));
}

#[test]
fn undo_is_refused_once_playback_has_moved_on() {
    let queued = enqueue(&enqueue(&enqueue(&idle(), 1), 2), 3);
    let playing = loaded(&queued);
    assert_eq!(
        attempt(&playing, Role::Guest),
        Err(Rejection::InvalidPlaybackState),
        "nothing to undo before a skip"
    );
    let skipped = command(&playing, Command::Skip, Role::Guest);
    let restarted = command(&skipped, Command::Restart, Role::Guest);
    assert_eq!(restarted.undo_skip_position(), None);
    assert_eq!(
        attempt(&restarted, Role::Guest),
        Err(Rejection::InvalidPlaybackState),
        "a restart ends the undo"
    );
    let skipped_twice = command(&skipped, Command::Skip, Role::Guest);
    let undone = attempt(&skipped_twice, Role::Guest).expect("the latest skip can be undone");
    assert_eq!(
        undone.state.current().map(|current| current.entry.id),
        Some(EntryId::new(2)),
        "only the latest skip is undone"
    );
    let emptied = command(
        &command(&loaded(&enqueue(&idle(), 1)), Command::Skip, Role::Guest),
        Command::AddToQueue(super::song()),
        Role::Guest,
    );
    assert_eq!(
        attempt(&emptied, Role::Guest),
        Err(Rejection::InvalidPlaybackState),
        "a song started after an idle skip ends the undo"
    );
}
