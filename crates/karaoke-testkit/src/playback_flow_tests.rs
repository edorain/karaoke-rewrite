use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Duration,
};

use karaoke_core::{
    Applied, ClientId, Command, Ctx, DisplayName, EntryId, Event, PlayToken, Playback,
    PlaybackObservation, Role, SongId, State, apply, apply_player_event,
};
use karaoke_player::{Player, PlayerEvent};

use crate::ScenarioHarness;

const SINGER: ClientId = ClientId::new(1);

fn request(state: &State, command: Command, entry_id: Option<EntryId>) -> Applied {
    apply(
        state,
        command,
        &Ctx {
            client: SINGER,
            role: Role::Guest,
            entry_id,
        },
    )
    .expect("guest intent is accepted")
}

fn start_load(harness: &mut ScenarioHarness, applied: &Applied, path: &Path) -> State {
    let Some(Event::PlaybackLoading(current)) = applied.events.last() else {
        panic!("core should request a load");
    };
    harness
        .player
        .load(path, current.play_token)
        .expect("fixture engine accepts load");
    assert_eq!(
        harness.player.next_event(),
        Some(PlayerEvent::Loaded(current.play_token)),
        "the engine confirms the same generation"
    );
    let started = apply_player_event(
        &applied.state,
        PlaybackObservation::Loaded(current.play_token),
    )
    .expect("core accepts the loaded observation");
    assert_eq!(
        started.events,
        [Event::PlaybackStarted(current.play_token)],
        "core requests playback"
    );
    harness
        .player
        .play()
        .expect("fixture engine starts playback");
    started.state
}

fn reach_end(harness: &mut ScenarioHarness) -> PlayToken {
    harness.advance(Duration::from_secs(1));
    let Some(PlayerEvent::Ended(token)) = harness.player.next_event() else {
        panic!("virtual playback should reach the end");
    };
    token
}

fn fixture(paths: [&Path; 2]) -> ScenarioHarness {
    let mut harness = ScenarioHarness::default();
    for path in paths {
        harness
            .player
            .set_duration(path.to_path_buf(), Duration::from_secs(1));
    }
    harness
}

#[test]
fn late_engine_end_after_skip_does_not_advance_the_replacement() {
    let first = SongId::new("first.mp4".to_owned()).expect("relative path");
    let second = SongId::new("second.mp4".to_owned()).expect("relative path");
    let state = State::new(
        BTreeSet::from([first.clone(), second.clone()]),
        BTreeMap::from([(SINGER, DisplayName::new("Singer".to_owned()))]),
    );
    let first_path = Path::new("/fixtures/first.mp4");
    let second_path = Path::new("/fixtures/second.mp4");
    let mut harness = fixture([first_path, second_path]);

    let added = request(
        &state,
        Command::AddToQueue(first.clone()),
        Some(EntryId::new(1)),
    );
    let playing = start_load(&mut harness, &added, first_path);
    let queued = request(&playing, Command::AddToQueue(second), Some(EntryId::new(2))).state;
    let late_end = reach_end(&mut harness);

    let skipped = request(&queued, Command::Skip, None);
    let replacement = start_load(&mut harness, &skipped, second_path);
    let ignored = apply_player_event(&replacement, PlaybackObservation::Ended(late_end))
        .expect("late end is ignored");
    assert_eq!(
        ignored.state, replacement,
        "the old callback leaves the replacement playing"
    );
    assert!(
        ignored.events.is_empty(),
        "old end triggers no engine action"
    );

    let final_end = reach_end(&mut harness);
    let finished = apply_player_event(&replacement, PlaybackObservation::Ended(final_end))
        .expect("the replacement ends naturally");
    assert_eq!(
        finished.events,
        [Event::PlaybackIdle],
        "the queue is exhausted"
    );
    assert_eq!(
        finished.state.playback(),
        &Playback::Idle,
        "the session is idle again"
    );

    let added = request(
        &finished.state,
        Command::AddToQueue(first),
        Some(EntryId::new(3)),
    );
    let playing = start_load(&mut harness, &added, first_path);
    let current = playing.current().expect("the new request plays");
    assert_eq!(
        current.entry.id,
        EntryId::new(3),
        "the new request is selected"
    );
    assert!(
        current.play_token > final_end,
        "the new load has a later generation"
    );
}
