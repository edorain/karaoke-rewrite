use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use karaoke_core::{
    Applied, ClientId, Command, Ctx, DisplayName, EntryId, PlayToken, PlaybackFailure,
    PlaybackObservation, Role, SongId, State, apply, apply_player_event, register_singer,
};
use tokio::time::Instant;

use super::{
    Board, Cause, Item, Next, Notice, Place, SHOWN_FOR, Screen, UP_NEXT_LEAD, UpNextWatch,
    announce, drawing, ordinal,
};

const MEI: ClientId = ClientId::new(1);
const EAN: ClientId = ClientId::new(2);

fn song(name: &str) -> SongId {
    SongId::new(format!("{name}.mp4")).expect("valid song path")
}

fn idle() -> State {
    State::new(
        BTreeSet::from([song("one"), song("two"), song("three")]),
        BTreeMap::from([
            (MEI, DisplayName::new("Mei".to_owned())),
            (EAN, DisplayName::new("Ean".to_owned())),
        ]),
    )
}

fn run(state: &State, command: Command, client: ClientId, id: u64) -> Applied {
    apply(
        state,
        command,
        &Ctx {
            client,
            role: Role::Host,
            entry_id: Some(EntryId::new(id)),
        },
    )
    .expect("command applies")
}

fn add(state: &State, name: &str, client: ClientId, id: u64) -> Applied {
    run(state, Command::AddToQueue(song(name)), client, id)
}

fn playing(state: &State) -> State {
    let token = state.current().expect("a current song").play_token;
    apply_player_event(state, PlaybackObservation::Loaded(token))
        .expect("load observed")
        .state
}

/// Mei's song one is playing; Ean's song two waits.
fn two_songs() -> State {
    let first = add(&idle(), "one", MEI, 1).state;
    let first = playing(&first);
    add(&first, "two", EAN, 2).state
}

fn notices(before: &State, applied: &Applied, cause: Cause) -> Vec<Item> {
    announce(before, &applied.events, &applied.state, cause)
}

#[test]
fn an_add_to_an_idle_room_says_it_starts_now() {
    let before = idle();
    let applied = add(&before, "one", MEI, 1);
    let items = notices(&before, &applied, Cause::Other);
    assert_eq!(items.len(), 1, "one notice per add");
    assert_eq!(items[0].token, None, "an add shows on any song");
    assert_eq!(
        items[0].notice.lines(),
        (
            "Mei added a song".to_owned(),
            "one.mp4 · starting now".to_owned()
        ),
        "the add names the singer, title and place"
    );
}

#[test]
fn an_add_during_a_song_gives_its_place_in_line() {
    let before = playing(&add(&idle(), "one", MEI, 1).state);
    let applied = add(&before, "two", EAN, 2);
    let items = notices(&before, &applied, Cause::Other);
    assert_eq!(
        items[0].notice.lines().1,
        "two.mp4 · 1st in line",
        "the first pending song is first in line"
    );
}

#[test]
fn ordinals_read_naturally() {
    let words: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 103, 111]
        .into_iter()
        .map(ordinal)
        .collect();
    assert_eq!(
        words,
        [
            "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "103rd", "111th"
        ],
        "English ordinals"
    );
}

#[test]
fn a_skip_names_who_skipped_and_shows_on_the_next_song() {
    let before = two_songs();
    let applied = run(&before, Command::Skip, MEI, 3);
    let next_token = applied.state.current().expect("next song").play_token;
    let items = notices(&before, &applied, Cause::Skip(MEI));
    assert_eq!(
        items,
        [Item {
            notice: Notice::Skipped {
                name: "Mei".to_owned(),
                next: Next {
                    title: "two.mp4".to_owned(),
                    singer: "Ean".to_owned(),
                },
            },
            token: Some(next_token),
        }],
        "the skip notice belongs to the next song"
    );
    assert_eq!(
        items[0].notice.lines(),
        (
            "Mei skipped the song".to_owned(),
            "Next: two.mp4 · Ean".to_owned()
        ),
        "skip wording"
    );
}

#[test]
fn a_skip_into_an_empty_queue_and_an_undone_skip_say_nothing() {
    let before = playing(&add(&idle(), "one", MEI, 1).state);
    let skipped = run(&before, Command::Skip, MEI, 2);
    assert!(
        notices(&before, &skipped, Cause::Skip(MEI)).is_empty(),
        "no next song, no notice"
    );
    let undone = run(&skipped.state, Command::UndoSkip, MEI, 3);
    assert!(
        notices(&skipped.state, &undone, Cause::UndoSkip).is_empty(),
        "undo re-adds the song without an add notice"
    );
}

#[test]
fn a_new_singer_is_welcomed() {
    let before = idle();
    let applied = register_singer(
        &before,
        ClientId::new(9),
        DisplayName::new("Ah Wai".to_owned()),
    )
    .expect("registered");
    let items = notices(&before, &applied, Cause::Other);
    assert_eq!(
        items[0].notice.lines(),
        (
            "Ah Wai joined".to_owned(),
            "Welcome to karaoke night".to_owned()
        ),
        "join wording"
    );
}

#[test]
fn a_failed_song_names_the_song_that_plays_instead() {
    let before = two_songs();
    let token = before.current().expect("current").play_token;
    let applied = apply_player_event(
        &before,
        PlaybackObservation::Error {
            token,
            reason: PlaybackFailure::EngineOperation,
        },
    )
    .expect("failure observed");
    let items = notices(&before, &applied, Cause::Other);
    assert_eq!(items.len(), 1, "one failure notice");
    assert_eq!(
        items[0].token,
        applied.state.current().map(|current| current.play_token),
        "the failure shows on the next song"
    );
    assert_eq!(
        items[0].notice.lines(),
        (
            "Couldn’t play one.mp4".to_owned(),
            "Moving on to two.mp4 · Ean".to_owned()
        ),
        "failure wording"
    );
}

#[test]
fn up_next_calls_the_next_singer_once_near_the_end() {
    assert_eq!(
        UP_NEXT_LEAD,
        Duration::from_secs(30),
        "thirty seconds of warning"
    );
    let state = two_songs();
    let token = state.current().expect("current").play_token;
    let mut watch = UpNextWatch::default();
    let length = Duration::from_secs(200);
    watch.length(token, length);
    let early = Duration::from_secs(169);
    assert_eq!(watch.position(&state, token, early), None, "too early");
    let item = watch
        .position(&state, token, Duration::from_secs(170))
        .expect("called at 30 seconds left");
    assert_eq!(item.token, Some(token), "only during this song");
    assert_eq!(
        item.notice.lines(),
        ("Up next: Ean".to_owned(), "two.mp4 · get ready".to_owned()),
        "up next wording"
    );
    assert_eq!(
        watch.position(&state, token, Duration::from_secs(190)),
        None,
        "called once per song"
    );
}

#[test]
fn up_next_needs_a_next_song_and_a_long_enough_song() {
    let alone = playing(&add(&idle(), "one", MEI, 1).state);
    let token = alone.current().expect("current").play_token;
    let mut watch = UpNextWatch::default();
    watch.length(token, Duration::from_secs(200));
    assert_eq!(
        watch.position(&alone, token, Duration::from_secs(190)),
        None,
        "nobody is next"
    );
    let state = two_songs();
    let token = state.current().expect("current").play_token;
    let mut watch = UpNextWatch::default();
    watch.length(token, Duration::from_secs(40));
    assert_eq!(
        watch.position(&state, token, Duration::from_secs(20)),
        None,
        "a short clip is not announced"
    );
}

fn added(singer: ClientId, title: &str) -> Item {
    Item {
        notice: Notice::Added {
            singer,
            name: "Mei".to_owned(),
            count: 1,
            title: title.to_owned(),
            place: Place::InLine(1),
        },
        token: None,
    }
}

fn joined(singer: ClientId) -> Item {
    Item {
        notice: Notice::Joined {
            singer,
            name: "Otter".to_owned(),
        },
        token: None,
    }
}

#[test]
fn notices_show_one_at_a_time_for_six_seconds() {
    let start = Instant::now();
    let song = Screen::Song(PlayToken::new(1));
    let mut board = Board::default();
    board.push(added(MEI, "one.mp4"), start);
    board.push(joined(EAN), start);
    assert!(
        matches!(
            board.current(song, start).map(|item| &item.notice),
            Some(Notice::Added { .. })
        ),
        "the first notice shows"
    );
    let almost = start + SHOWN_FOR - Duration::from_millis(1);
    assert!(
        matches!(
            board.current(song, almost).map(|item| &item.notice),
            Some(Notice::Added { .. })
        ),
        "it stays for six seconds"
    );
    assert!(
        matches!(
            board
                .current(song, start + SHOWN_FOR)
                .map(|item| &item.notice),
            Some(Notice::Joined { .. })
        ),
        "then the next one takes its turn"
    );
    assert_eq!(
        board.current(song, start + SHOWN_FOR * 2),
        None,
        "the board empties"
    );
}

#[test]
fn a_burst_of_adds_from_one_singer_becomes_one_notice() {
    let start = Instant::now();
    let song = Screen::Song(PlayToken::new(1));
    let mut board = Board::default();
    board.push(added(MEI, "one.mp4"), start);
    board.current(song, start);
    board.push(added(MEI, "two.mp4"), start + Duration::from_secs(2));
    board.push(added(MEI, "three.mp4"), start + Duration::from_secs(3));
    let shown = board
        .current(song, start + Duration::from_secs(8))
        .expect("the merged notice is still up");
    assert_eq!(
        shown.notice.lines(),
        (
            "Mei added 3 songs".to_owned(),
            "Latest: three.mp4 · 1st in line".to_owned()
        ),
        "the count and the latest song"
    );
    board.push(added(EAN, "four.mp4"), start + Duration::from_secs(8));
    assert!(
        board
            .current(song, start + Duration::from_millis(8500))
            .is_some_and(|item| matches!(item.notice, Notice::Added { count: 3, .. })),
        "another singer's add waits its turn"
    );
}

#[test]
fn a_notice_for_one_song_waits_for_it_and_is_dropped_once_it_has_passed() {
    let start = Instant::now();
    let mut board = Board::default();
    let mut skipped = joined(EAN);
    skipped.token = Some(PlayToken::new(2));
    board.push(skipped, start);
    assert_eq!(
        board.current(Screen::Song(PlayToken::new(1)), start),
        None,
        "not on the song before"
    );
    assert_eq!(
        board.current(Screen::Other, start),
        None,
        "not while loading"
    );
    assert!(
        board
            .current(Screen::Song(PlayToken::new(2)), start)
            .is_some(),
        "shown on its song"
    );
    let mut late = joined(EAN);
    late.token = Some(PlayToken::new(2));
    let mut board = Board::default();
    board.push(late, start);
    assert_eq!(
        board.current(Screen::Song(PlayToken::new(3)), start),
        None,
        "a later song drops it"
    );
    assert_eq!(
        board.current(Screen::Song(PlayToken::new(2)), start),
        None,
        "and it does not come back"
    );
}

#[test]
fn a_notice_that_never_finds_a_song_expires() {
    let start = Instant::now();
    let mut board = Board::default();
    board.push(joined(EAN), start);
    board.current(Screen::Other, start + Duration::from_secs(19));
    assert!(
        board
            .current(Screen::Other, start + Duration::from_secs(20))
            .is_none(),
        "nothing to show on"
    );
    assert_eq!(
        board.current(
            Screen::Song(PlayToken::new(1)),
            start + Duration::from_secs(21)
        ),
        None,
        "dropped after twenty seconds in the queue"
    );
}

#[test]
fn a_rename_updates_notices_that_have_not_finished() {
    let start = Instant::now();
    let song = Screen::Song(PlayToken::new(1));
    let mut board = Board::default();
    board.push(joined(EAN), start);
    board.current(song, start);
    board.rename(EAN, "Ean");
    assert_eq!(
        board.current(song, start).map(|item| item.notice.lines().0),
        Some("Ean joined".to_owned()),
        "the welcome uses the chosen name"
    );
}

#[test]
fn the_card_sits_top_left_and_keeps_user_text_inert() {
    let notice = Notice::Ready {
        title: "{\\pos(0,0)}Evil".to_owned(),
        place: Place::Now,
    };
    let ass = drawing(&notice);
    assert!(
        ass.starts_with("{\\an7\\pos(40,36)\\p1"),
        "card at the top left: {ass}"
    );
    assert!(
        ass.contains("｛＼pos(0,0)｝Evil · starting now"),
        "braces and backslashes from titles are shown, not obeyed: {ass}"
    );
    assert_eq!(ass.lines().count(), 5, "card, icon, glyph and two lines");
}

#[test]
fn long_titles_give_way_before_the_place_in_line() {
    let notice = Notice::Ready {
        title: "A".repeat(120),
        place: Place::InLine(2),
    };
    let ass = drawing(&notice);
    let detail = ass.lines().last().expect("detail line");
    assert!(
        detail.ends_with("A… · 2nd in line"),
        "the title is shortened, the place stays: {detail}"
    );
    let wide = Notice::Ready {
        title: "海阔天空".repeat(20),
        place: Place::Now,
    };
    let detail = drawing(&wide).lines().last().expect("detail").to_owned();
    let shown = detail
        .chars()
        .filter(|character| *character == '海')
        .count();
    assert!(shown <= 5, "wide characters take more room: {detail}");
    let short = Notice::Joined {
        singer: MEI,
        name: "Mei".to_owned(),
    };
    assert!(!drawing(&short).contains('…'), "short lines are left whole");
}
