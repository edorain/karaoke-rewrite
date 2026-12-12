use std::{io, path::Path, time::Duration};

use karaoke_core::{PlayToken, SongId, Volume};
use karaoke_library::{MediaStore, ScanReport, Song};
use karaoke_player::{Player, PlayerEvent};

use crate::{FakeMediaStore, FakePlayer, ScenarioHarness};

#[test]
fn harness_preserves_titles_and_reports_store_errors() {
    let title = "夜の歌 🎤 Cafe\u{301}";
    let song = Song {
        id: SongId::new(format!("Originals/{title}.MP4")).expect("valid relative path"),
        title: title.to_owned(),
    };
    let mut scenario = ScenarioHarness::default();
    scenario.media_store.set_report(ScanReport {
        songs: vec![song.clone()],
        warnings: Vec::new(),
    });

    let scan = scenario.media_store.scan().expect("scan fixture catalog");
    assert_eq!(
        scan.songs,
        vec![song],
        "scan preserves the original title and ID"
    );

    scenario
        .media_store
        .fail_with(io::ErrorKind::PermissionDenied);
    let failure = scenario
        .media_store
        .scan()
        .expect_err("configured scan failure");
    assert_eq!(
        failure.kind(),
        io::ErrorKind::PermissionDenied,
        "the caller sees the configured failure"
    );

    scenario.media_store.set_report(ScanReport::default());
    assert_eq!(
        scenario
            .media_store
            .scan()
            .expect("scan fixture catalog")
            .songs,
        Vec::new(),
        "a later scan can recover"
    );
}

#[test]
fn player_advances_only_during_playback_and_ends_once() {
    let mut scenario = ScenarioHarness::default();
    let path = Path::new("/fixture/sing.mp4");
    let token = PlayToken::new(4);
    let second = Duration::from_secs(1);
    scenario
        .player
        .set_duration(path.to_path_buf(), Duration::from_secs(2));

    scenario
        .player
        .load(path, token)
        .expect("load fixture song");
    assert_eq!(
        scenario.player.next_event(),
        Some(PlayerEvent::Loaded(token)),
        "load reports its generation"
    );
    scenario.advance(second);
    assert_eq!(
        scenario.player.next_event(),
        None,
        "loaded media waits for play"
    );

    scenario.player.play().expect("start playback");
    scenario.advance(second);
    assert_eq!(
        scenario.player.next_event(),
        Some(PlayerEvent::Position {
            token,
            elapsed: second
        }),
        "playing reports virtual position"
    );

    scenario.player.pause().expect("pause playback");
    scenario.advance(second);
    assert_eq!(scenario.player.next_event(), None, "pause freezes playback");

    scenario.player.resume().expect("resume playback");
    scenario.advance(second);
    assert_eq!(
        scenario.player.next_event(),
        Some(PlayerEvent::Ended(token)),
        "resume reaches the end"
    );
    scenario.advance(second);
    assert_eq!(
        scenario.player.next_event(),
        None,
        "the end is emitted only once"
    );
    assert_eq!(
        scenario.clock().now(),
        Duration::from_secs(5),
        "the clock includes paused and idle time"
    );
}

#[test]
fn queued_callbacks_keep_their_original_token_after_replacement() {
    let mut player = FakePlayer::default();
    let path = Path::new("/fixture/sing.mp4");
    let first = PlayToken::new(4);
    let replacement = PlayToken::new(5);
    player.set_duration(path.to_path_buf(), Duration::from_secs(2));

    player.load(path, first).expect("issue initial load");
    player.stop().expect("stop player");
    player
        .load(path, replacement)
        .expect("issue replacement load");
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Loaded(first)),
        "an in-flight callback retains its old token"
    );
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Loaded(replacement)),
        "the replacement retains its new token"
    );
}

#[test]
fn missing_media_and_engine_exit_are_observable() {
    let mut player = FakePlayer::default();
    let path = Path::new("/fixture/sing.mp4");
    let first = PlayToken::new(4);
    let next = PlayToken::new(5);
    player.load(path, first).expect("issue initial load");
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Error {
            token: first,
            kind: io::ErrorKind::NotFound
        }),
        "a missing file surfaces to the caller"
    );

    player.set_duration(path.to_path_buf(), Duration::from_secs(2));
    player.load(path, next).expect("issue next load");
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Loaded(next)),
        "the player can load another song"
    );
    player.play().expect("start playback");
    player.fail_active(io::ErrorKind::BrokenPipe);
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Error {
            token: next,
            kind: io::ErrorKind::BrokenPipe
        }),
        "an engine exit reports the active generation"
    );
    player.advance(Duration::from_secs(3));
    assert_eq!(player.next_event(), None, "the failed song stops advancing");
}

#[test]
fn seek_volume_and_stop_work_on_the_fake() {
    let mut player = FakePlayer::default();
    let path = Path::new("/fixture/sing.mp4");
    let token = PlayToken::new(1);
    player.set_duration(path.to_path_buf(), Duration::from_secs(3));

    let volume = Volume::new(44).expect("valid volume");
    player.set_volume(volume).expect("set fixture volume");
    player.load(path, token).expect("load fixture song");
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Loaded(token)),
        "fixture is loaded"
    );
    assert_eq!(
        player.volume(),
        Some(volume),
        "load preserves explicitly set volume"
    );

    player.play().expect("start playback");
    player
        .seek(Duration::from_secs(1))
        .expect("seek fixture source");
    player.advance(Duration::from_secs(1));
    assert_eq!(
        player.next_event(),
        Some(PlayerEvent::Position {
            token,
            elapsed: Duration::from_secs(2)
        }),
        "playback continues from the seek target"
    );
    player.stop().expect("stop player");
    player.advance(Duration::from_secs(3));
    assert_eq!(
        player.next_event(),
        None,
        "stop cancels further playback events"
    );
}

#[test]
fn fake_store_starts_with_an_empty_catalog() {
    let store = FakeMediaStore::default();
    assert_eq!(
        store.scan().expect("scan empty fixture catalog"),
        ScanReport::default(),
        "fixture starts empty"
    );
}
