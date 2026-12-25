use std::{io, time::Duration};

use karaoke_core::PlayToken;

use crate::PlayerEvent;

use super::IpcEvents;

#[test]
fn generation_is_bound_to_the_single_playlist_entry() {
    let token = PlayToken::new(17);
    let mut events = IpcEvents::new(token);
    assert_eq!(
        events
            .decode(br#"{"event":"file-loaded"}"#)
            .expect("valid frame"),
        None,
        "an unbound load is ignored"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"start-file","playlist_entry_id":5}"#)
            .expect("start"),
        None,
        "start establishes the playlist ID"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"file-loaded"}"#)
            .expect("loaded"),
        Some(PlayerEvent::Loaded(token)),
        "the actor sees the generation ready"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"eof","playlist_entry_id":4}"#)
            .expect("old end"),
        None,
        "another playlist ID cannot finish this load"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"property-change","name":"playback-time","data":1.25}"#)
            .expect("position"),
        Some(PlayerEvent::Position {
            token,
            elapsed: Duration::from_millis(1250)
        }),
        "positions use elapsed media time"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"eof","playlist_entry_id":5}"#)
            .expect("matching end"),
        Some(PlayerEvent::Ended(token)),
        "the bound entry reports its end"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"eof","playlist_entry_id":5}"#)
            .expect("duplicate end"),
        None,
        "terminal observations are emitted once"
    );
}

#[test]
fn mpv_reports_decode_and_command_failures_for_the_active_token() {
    let token = PlayToken::new(9);
    let mut events = IpcEvents::new(token);
    let expected = Some(PlayerEvent::Error {
        token,
        kind: io::ErrorKind::InvalidData,
    });
    assert_eq!(
        events
            .decode(br#"{"event":"start-file","playlist_entry_id":1}"#)
            .expect("start"),
        None,
        "load is still in progress"
    );
    assert_eq!(
        events
            .decode(br#"{"event":"end-file","reason":"error","playlist_entry_id":1}"#)
            .expect("decode error"),
        expected,
        "a failing file is reported even before ready"
    );
    let mut command = IpcEvents::new(token);
    assert_eq!(
        command
            .decode(br#"{"request_id":2,"error":"invalid parameter"}"#)
            .expect("command error"),
        expected,
        "an IPC rejection is reported to the worker"
    );
    assert!(
        command.decode(b"not-json").is_err(),
        "invalid IPC framing is detectable"
    );
}

#[test]
fn a_duplicate_ready_observation_is_ignored() {
    let mut events = IpcEvents::new(PlayToken::new(3));
    let start = br#"{"event":"start-file","playlist_entry_id":5}"#;
    let loaded = br#"{"event":"file-loaded"}"#;
    assert!(
        events.decode(start).expect("valid start").is_none(),
        "start only binds a playlist ID"
    );
    assert!(
        events.decode(loaded).expect("valid filed-loaded").is_some(),
        "ready is announced"
    );
    assert!(
        events.decode(loaded).expect("valid duplicate").is_none(),
        "duplicate ready is ignored"
    );
}

#[test]
fn enter_requests_one_skip_for_the_ready_generation() {
    let token = PlayToken::new(21);
    let mut events = IpcEvents::new(token);
    let skip = br#"{"event":"client-message","args":["karaoke-skip"]}"#;
    let start = br#"{"event":"start-file","playlist_entry_id":5}"#;
    let loaded = br#"{"event":"file-loaded"}"#;
    let eof = br#"{"event":"end-file","reason":"eof","playlist_entry_id":5}"#;

    assert_eq!(events.decode(skip).expect("valid message"), None);
    assert_eq!(events.decode(start).expect("valid start"), None);
    assert_eq!(
        events.decode(loaded).expect("valid load"),
        Some(PlayerEvent::Loaded(token))
    );
    assert_eq!(
        events
            .decode(br#"{"event":"client-message","args":["another-action"]}"#)
            .expect("valid message"),
        None
    );
    assert_eq!(
        events.decode(skip).expect("valid shortcut"),
        Some(PlayerEvent::SkipRequested(token))
    );
    assert_eq!(events.decode(skip).expect("duplicate shortcut"), None);
    assert_eq!(events.decode(eof).expect("late EOF"), None);
}

#[test]
#[ignore = "requires mpv and local IPC support"]
fn idle_display_is_supervised_without_a_song_generation() {
    use crate::{MpvOptions, MpvOutput, MpvPlayer, Player};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let handle = runtime.handle().clone();
    runtime.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let mut player = MpvPlayer::new(
                handle,
                MpvOptions {
                    output: MpvOutput::Headless,
                    ..MpvOptions::default()
                },
            );
            player
                .show_idle("{\\an5\\pos(640,360)}Scan to join")
                .unwrap();
            assert_eq!(player.active_token(), None);
            assert_eq!(player.poll_event(Duration::ZERO).unwrap(), None);
            assert!(player.idle.is_some());
            let token = PlayToken::new(1);
            player
                .load_file(std::fs::File::open("/dev/null").unwrap(), token)
                .unwrap();
            assert_eq!(player.active_token(), Some(token));
            assert!(player.idle.is_none());
            player
                .show_idle("{\\an5\\pos(640,360)}Scan to join")
                .unwrap();
            assert_eq!(player.active_token(), None);
            assert!(player.idle.is_some());
            player.stop().unwrap();
            assert!(player.idle.is_none());
        })
        .await
        .unwrap();
    });
}

#[test]
fn exit_controls_require_confirmation_only_during_playback() {
    use super::window::{Action, Controls, Input};
    let mut idle = Controls::Idle;
    assert_eq!(idle.apply(Input::Escape), Action::Exit);
    let mut playing = Controls::Playing;
    assert_eq!(playing.apply(Input::Confirm), Action::None);
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(playing.apply(Input::Escape), Action::HidePrompt);
    assert_eq!(playing.apply(Input::Confirm), Action::None);
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(playing.apply(Input::Cancel), Action::HidePrompt);
    assert_eq!(playing.apply(Input::Escape), Action::ShowPrompt);
    assert_eq!(playing.apply(Input::Confirm), Action::Exit);
}

#[test]
fn idle_exit_button_only_accepts_clicks_inside_its_bounds() {
    use super::window::{Action, Controls, Input};
    let mut idle = Controls::Idle;
    assert_eq!(idle.apply(Input::Click(100.0, 100.0)), Action::None);
    assert_eq!(idle.apply(Input::Click(640.0, 660.0)), Action::Exit);
    let mut playing = Controls::Playing;
    assert_eq!(playing.apply(Input::Click(640.0, 660.0)), Action::None);
}

#[test]
#[ignore = "requires mpv and local IPC support"]
fn actual_mpv_exit_bindings_confirm_or_cancel_and_exit_from_idle() {
    use super::{Engine, MpvOptions, MpvOutput, window::Controls};
    use serde_json::json;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        };
        let mut engine = Engine::start(&options, None, PlayToken::new(0), None)
            .await
            .unwrap();
        engine.present_idle("Scan to join").await.unwrap();
        engine.window = Controls::Playing;
        engine.bind_exit().await.unwrap();
        for (key, exit) in [
            ("y", false),
            ("ESC", false),
            ("n", false),
            ("ESC", false),
            ("y", true),
        ] {
            engine.exchange(json!(["keypress", key])).await.unwrap();
            tokio::time::timeout(Duration::from_secs(2), async {
                while engine.events.window_input.is_empty() {
                    engine.poll_event(Duration::from_millis(40)).await.unwrap();
                }
            })
            .await
            .unwrap();
            assert_eq!(engine.service_exit().await.unwrap(), exit);
        }
        engine.window = Controls::Idle;
        engine.bind_exit().await.unwrap();
        engine.exchange(json!(["keypress", "ESC"])).await.unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while engine.events.window_input.is_empty() {
                engine.poll_event(Duration::from_millis(40)).await.unwrap();
            }
        })
        .await
        .unwrap();
        assert!(engine.service_exit().await.unwrap());
        engine.stop().await.unwrap();
    });
}

#[test]
fn room_notices_use_their_own_overlay_slot() {
    use serde_json::json;
    assert_eq!(
        super::notice_command(Some("hello")),
        json!([
            "osd-overlay",
            44_i32,
            "ass-events",
            "hello",
            1280_i32,
            720_i32,
            1_i32
        ]),
        "notice drawn in slot 44 at the shared 1280x720 scale"
    );
    assert_eq!(
        super::notice_command(None),
        json!(["osd-overlay", 44_i32, "none", ""]),
        "removing a notice leaves the QR and exit prompt alone"
    );
}
