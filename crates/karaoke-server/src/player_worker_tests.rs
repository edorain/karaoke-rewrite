use std::{fs, time::Duration};

use karaoke_core::{EntryId, PlaybackFailure, PlaybackObservation, SongId};
use karaoke_library::FileMediaStore;
use karaoke_player::{MpvOptions, MpvOutput};
use tokio::{
    sync::{mpsc, watch},
    task::JoinSet,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use crate::{
    actor::Message,
    player_worker::{Desired, Mode, Selection, run},
};

#[tokio::test]
async fn missing_source_and_unavailable_engine_report_their_generations() {
    use karaoke_core::PlayToken;

    let root = tempfile::tempdir().expect("isolated library");
    fs::write(root.path().join("present.mp4"), b"fixture").expect("fixture media");
    let store = FileMediaStore::new(root.path().to_str().expect("UTF-8 root").into());
    let options = MpvOptions {
        executable: root.path().join("no-mpv-executable"),
        output: MpvOutput::Headless,
        fullscreen_screen: None,
    };
    let (desired, watch) = watch::channel(Desired::default());
    let (actor, mut mailbox) = mpsc::channel(4);
    let stop = CancellationToken::new();
    let worker_stop = stop.clone();
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || run(&store, options, watch, &actor, &worker_stop));
    for (generation, song, reason) in [
        (1, "missing.mp4", PlaybackFailure::SourceUnavailable),
        (2, "present.mp4", PlaybackFailure::EngineOperation),
    ] {
        let token = PlayToken::new(generation);
        desired.send_replace(Desired {
            track: Some(Selection {
                entry: EntryId::new(generation),
                song: SongId::new(song.to_owned()).expect("relative ID"),
                token,
                mode: Mode::Loading,
            }),
            volume: None,
        });
        let message = timeout(Duration::from_secs(2), mailbox.recv())
            .await
            .expect("worker reports promptly")
            .expect("actor receives observation");
        let Message::PlayerObserved(actual) = message else {
            panic!("expected worker playback observation");
        };
        assert_eq!(
            actual,
            PlaybackObservation::Error { token, reason },
            "failure retains its load generation"
        );
    }
    stop.cancel();
    drop(desired);
    timeout(Duration::from_secs(3), tasks.join_next())
        .await
        .expect("worker shuts down")
        .expect("worker was spawned")
        .expect("worker did not panic")
        .expect("worker cleanup succeeds");
}

fn make_video(root: &std::path::Path) {
    let output = std::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=160x90:r=10",
            "-t",
            "1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(root.join("sample.mp4"))
        .output()
        .expect("FFmpeg generates the smoke fixture");
    assert!(
        output.status.success(),
        "FFmpeg failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn next_engine_event(player: &mut karaoke_player::MpvPlayer) -> karaoke_player::PlayerEvent {
    let start = tokio::time::Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(event) = player
            .poll_event(Duration::from_millis(100))
            .expect("mpv IPC responds")
        {
            return event;
        }
    }
    panic!("mpv produced no observation");
}

fn exercise_real_mpv(runtime: tokio::runtime::Handle) {
    use karaoke_core::{PlayToken, Volume};
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};

    let root = tempfile::tempdir().expect("isolated fixture root");
    make_video(root.path());
    let store = FileMediaStore::new(root.path().to_str().expect("UTF-8 fixture root").into());
    let song = SongId::new("sample.mp4".to_owned()).expect("valid fixture path");
    let mut player = MpvPlayer::new(
        runtime,
        MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        },
    );
    let first = PlayToken::new(1);
    let replacement = PlayToken::new(2);
    player
        .set_volume(Volume::new(60).expect("valid volume"))
        .expect("idle volume");
    player
        .load_file(store.open_song(&song).expect("checked file"), first)
        .expect("mpv starts");
    assert_eq!(
        next_engine_event(&mut player),
        PlayerEvent::Loaded(first),
        "first generation loads"
    );

    player
        .load_file(
            store.open_song(&song).expect("reopen checked file"),
            replacement,
        )
        .expect("mpv replaces first process");
    assert_eq!(
        next_engine_event(&mut player),
        PlayerEvent::Loaded(replacement),
        "replacement has its own load"
    );
    player.play().expect("start playback");
    let end = loop {
        let event = next_engine_event(&mut player);
        if matches!(event, PlayerEvent::Ended(_) | PlayerEvent::Error { .. }) {
            break event;
        }
    };
    assert_eq!(
        end,
        PlayerEvent::Ended(replacement),
        "the replacement reaches EOF on its own generation"
    );
    player.stop().expect("process is reaped");
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_plays_checked_mp4_to_headless_eof() {
    let runtime = tokio::runtime::Handle::current();
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || exercise_real_mpv(runtime));
    timeout(Duration::from_secs(25), tasks.join_next())
        .await
        .expect("headless playback and cleanup are bounded")
        .expect("mpv test task was spawned")
        .expect("mpv test task succeeds");
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_accepts_join_qr_overlay_without_interrupting_playback() {
    use karaoke_core::PlayToken;
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};
    let runtime = tokio::runtime::Handle::current();
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || {
        let root = tempfile::tempdir().unwrap();
        make_video(root.path());
        let mut player = MpvPlayer::new(
            runtime,
            MpvOptions {
                output: MpvOutput::Headless,
                ..MpvOptions::default()
            },
        );
        let token = PlayToken::new(1);
        player.load(&root.path().join("sample.mp4"), token).unwrap();
        assert_eq!(next_engine_event(&mut player), PlayerEvent::Loaded(token));
        let drawing = crate::web::join_qr_overlay("http://192.0.2.2:8787")
            .unwrap()
            .unwrap();
        player.set_join_qr(Some(&drawing)).unwrap();
        player.set_join_qr(None).unwrap();
        player.play().unwrap();
        loop {
            match next_engine_event(&mut player) {
                PlayerEvent::Ended(ended) => {
                    assert_eq!(ended, token);
                    break;
                }
                PlayerEvent::Error { .. } => panic!("overlay disrupted playback"),
                PlayerEvent::Loaded(_)
                | PlayerEvent::Position { .. }
                | PlayerEvent::Duration { .. }
                | PlayerEvent::SkipRequested(_) => {}
            }
        }
        player.stop().unwrap();
    });
    timeout(Duration::from_secs(25), tasks.join_next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_rejects_invalid_instrumental_and_can_retry_on_the_same_load() {
    let runtime = tokio::runtime::Handle::current();
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || exercise_audio_fallback(runtime));
    timeout(Duration::from_secs(25), tasks.join_next())
        .await
        .expect("headless playback and cleanup are bounded")
        .expect("mpv test task was spawned")
        .expect("mpv test task succeeds");
}

fn exercise_audio_fallback(runtime: tokio::runtime::Handle) {
    use karaoke_core::PlayToken;
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};

    let root = tempfile::tempdir().expect("isolated audio fixture");
    let video = root.path().join("song.mp4");
    let audio = root.path().join("instrumental.mp4");
    let output = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=160x90:r=10",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440",
            "-t",
            "2",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
        ])
        .arg(&video)
        .output()
        .expect("FFmpeg starts");
    assert!(output.status.success(), "{output:?}");
    fs::write(&audio, b"not a FLAC").expect("unreadable audio fixture");

    let mut player = MpvPlayer::new(
        runtime,
        MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        },
    );
    let token = PlayToken::new(1);
    player.load(&video, token).expect("mpv loads the MP4");
    assert_eq!(next_engine_event(&mut player), PlayerEvent::Loaded(token));
    assert!(player.select_audio(Some(&audio)).is_err());
    assert_eq!(player.active_token(), Some(token));

    let output = std::process::Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-i"])
        .arg(&video)
        .args(["-map", "0:a:0", "-f", "flac"])
        .arg(&audio)
        .output()
        .expect("FFmpeg starts");
    assert!(output.status.success(), "{output:?}");
    player
        .select_audio(Some(&audio))
        .expect("a validated FLAC can be selected on the same load");
    player
        .select_audio(None)
        .expect("Original is still available");
    player.stop().expect("process is reaped");
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_resolves_preferred_audio_before_playback() {
    use std::sync::Arc;

    use karaoke_core::PlayToken;
    use karaoke_jobs::Separator;
    use karaoke_protocol::WireAudioMode::{Instrumental, Original};

    use crate::player_worker::{AudioInput, Sources, run_with_audio};

    let root = tempfile::tempdir().expect("isolated library");
    let video = root.path().join("song.mp4");
    make_audio_video(&video);
    let separator = Separator::check("/usr/bin/true".into(), root.path(), None, 1 << 20)
        .await
        .expect("separator cache available");
    let instrumental = separator.prepared_path(&fs::metadata(&video).expect("source metadata"));
    let store = FileMediaStore::new(root.path().to_str().expect("UTF-8 root").into());
    let (desired, watch) = watch::channel(Desired::default());
    let (actor, mut mailbox) = mpsc::channel(16);
    let (_requests, audio) = mpsc::channel(1);
    let stop = CancellationToken::new();
    let worker_stop = stop.clone();
    let mut workers = JoinSet::new();
    workers.spawn_blocking(move || {
        run_with_audio(
            Sources {
                store: &store,
                audio: Some(AudioInput::new(Arc::new(separator), audio)),
            },
            MpvOptions {
                output: MpvOutput::Headless,
                ..MpvOptions::default()
            },
            watch,
            &actor,
            &worker_stop,
        )
    });
    for (generation, expected) in [(1, Original), (2, Instrumental)] {
        if expected == Instrumental {
            write_instrumental(&video, &instrumental);
        }
        let token = PlayToken::new(generation);
        desired.send_replace(Desired {
            track: Some(Selection {
                entry: EntryId::new(generation),
                song: SongId::new("song.mp4".into()).expect("relative ID"),
                token,
                mode: Mode::LoadingInstrumental,
            }),
            volume: None,
        });
        assert_eq!(startup_audio_result(&mut mailbox).await, (token, expected));
    }
    stop.cancel();
    drop(desired);
    timeout(Duration::from_secs(3), workers.join_next())
        .await
        .expect("worker shuts down")
        .expect("worker exists")
        .expect("worker joins")
        .expect("mpv cleanup succeeds");
}

fn make_audio_video(video: &std::path::Path) {
    let output = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=s=160x90:r=10",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440",
            "-t",
            "2",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
        ])
        .arg(video)
        .output()
        .expect("FFmpeg starts");
    assert!(output.status.success(), "{output:?}");
}

fn write_instrumental(video: &std::path::Path, instrumental: &std::path::Path) {
    let output = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(video)
        .args(["-map", "0:a:0", "-f", "flac"])
        .arg(instrumental)
        .output()
        .expect("FFmpeg starts");
    assert!(output.status.success(), "{output:?}");
}

async fn startup_audio_result(
    mailbox: &mut mpsc::Receiver<Message>,
) -> (karaoke_core::PlayToken, karaoke_protocol::WireAudioMode) {
    timeout(Duration::from_secs(6), async {
        loop {
            let message = mailbox.recv().await.expect("worker observation");
            if let Message::StartupAudioLoaded(token, mode) = message {
                return (token, mode);
            }
            assert!(
                matches!(
                    message,
                    Message::PlayerObserved(PlaybackObservation::Position { .. })
                ),
                "expected audio resolution before playback starts",
            );
        }
    })
    .await
    .expect("mpv resolves startup audio promptly")
}

fn exercise_mpv_seek(runtime: tokio::runtime::Handle) {
    use karaoke_core::PlayToken;
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};

    let root = tempfile::tempdir().unwrap();
    let video = root.path().join("sample.mp4");
    make_audio_video(&video);
    let mut player = MpvPlayer::new(
        runtime,
        MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        },
    );
    let token = PlayToken::new(1);
    player.load(&video, token).unwrap();
    assert_eq!(next_engine_event(&mut player), PlayerEvent::Loaded(token));

    let started = tokio::time::Instant::now();
    loop {
        assert!(
            started.elapsed() < Duration::from_secs(6),
            "mpv reports duration"
        );
        if let PlayerEvent::Duration {
            token: reported,
            length,
        } = next_engine_event(&mut player)
        {
            assert_eq!(reported, token);
            assert_eq!(length, Duration::from_secs(2));
            break;
        }
    }
    for millis in [1400, 400] {
        let target = Duration::from_millis(millis);
        player.seek(target).unwrap();
        let started = tokio::time::Instant::now();
        loop {
            assert!(
                started.elapsed() < Duration::from_secs(6),
                "mpv reports seek position"
            );
            if let PlayerEvent::Position {
                token: reported,
                elapsed,
            } = next_engine_event(&mut player)
                && elapsed.abs_diff(target) < Duration::from_millis(110)
            {
                assert_eq!(reported, token);
                break;
            }
        }
    }
    player.stop().unwrap();
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_seek_reports_forward_and_backward_positions_while_paused() {
    let runtime = tokio::runtime::Handle::current();
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || exercise_mpv_seek(runtime));
    timeout(Duration::from_secs(25), tasks.join_next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_confirms_remembered_tuning_before_playback() {
    use crate::player_worker::{Controls, Sources, remembered::SourceVersion, run_with_controls};
    let root = tempfile::tempdir().unwrap();
    let video = root.path().join("song.mp4");
    make_audio_video(&video);
    let version = SourceVersion::from(&fs::metadata(&video).unwrap());
    let store = FileMediaStore::new(root.path().to_str().unwrap().into());
    let (desired, watch) = watch::channel(Desired::default());
    let (actor, mut mailbox) = mpsc::channel(16);
    let (_requests, tuning) = mpsc::channel(1);
    let stop = CancellationToken::new();
    let worker_stop = stop.clone();
    let mut workers = JoinSet::new();
    workers.spawn_blocking(move || {
        run_with_controls(
            Sources {
                store: &store,
                audio: None,
            },
            MpvOptions {
                output: MpvOutput::Headless,
                ..MpvOptions::default()
            },
            Controls {
                desired: watch,
                seeks: None,
                tuning: Some(tuning),
            },
            &actor,
            &worker_stop,
        )
    });
    let token = karaoke_core::PlayToken::new(1);
    desired.send_replace(Desired {
        track: Some(Selection {
            entry: EntryId::new(1),
            song: SongId::new("song.mp4".into()).unwrap(),
            token,
            mode: Mode::Loading,
        }),
        volume: None,
    });
    confirm_startup_tuning(&mut mailbox, token, version).await;
    stop.cancel();
    drop(desired);
    timeout(Duration::from_secs(3), workers.join_next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .unwrap();
}

async fn confirm_startup_tuning(
    mailbox: &mut mpsc::Receiver<Message>,
    token: karaoke_core::PlayToken,
    version: crate::player_worker::remembered::SourceVersion,
) {
    use crate::player_worker::remembered::Settings;
    use karaoke_core::{Semitones, Tempo};
    let expected = Settings {
        pitch: Semitones::new(3).unwrap(),
        tempo: Tempo::new(75).unwrap(),
        video_offset: karaoke_core::VideoOffset::NEUTRAL,
    };
    let message = timeout(Duration::from_secs(6), mailbox.recv())
        .await
        .unwrap()
        .unwrap();
    let Message::TuningSource(actual, source, reply) = message else {
        panic!("expected opened source");
    };
    assert_eq!((actual, source), (token, Some(version)));
    reply.send(expected).unwrap();
    timeout(Duration::from_secs(6), async {
        let mut confirmed = false;
        loop {
            let message = mailbox.recv().await.unwrap();
            if let Message::StartupTuningFinished(actual, settings) = message {
                assert_eq!((actual, settings), (token, expected));
                confirmed = true;
            } else if let Message::PlayerObserved(observation) = message {
                if observation == PlaybackObservation::Loaded(token) {
                    assert!(confirmed, "tuning must be confirmed before playback");
                    break;
                }
                assert!(
                    matches!(observation, PlaybackObservation::Position { .. }),
                    "unexpected observation: {observation:?}"
                );
            } else {
                panic!("unexpected message during startup");
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_applies_analyzed_loudness_through_tuning_seek_and_audio_switch() {
    use karaoke_jobs::{LoudnessFormat, analyze_loudness};

    let root = tempfile::tempdir().unwrap();
    let video = root.path().join("song.mp4");
    let instrumental = root.path().join("song.flac");
    make_audio_video(&video);
    write_instrumental(&video, &instrumental);
    let shutdown = CancellationToken::new();
    let original = analyze_loudness(
        fs::File::open(&video).unwrap(),
        LoudnessFormat::Mp4,
        &shutdown,
    )
    .await
    .unwrap();
    let accompaniment = analyze_loudness(
        fs::File::open(&instrumental).unwrap(),
        LoudnessFormat::Flac,
        &shutdown,
    )
    .await
    .unwrap();
    assert!(original.integrated_tenths < -100_i32);
    assert!(accompaniment.integrated_tenths < -100_i32);
    let runtime = tokio::runtime::Handle::current();
    let mut workers = JoinSet::new();
    workers.spawn_blocking(move || {
        exercise_real_loudness(
            runtime,
            &video,
            &instrumental,
            &original.gains,
            &accompaniment.gains,
        );
    });
    timeout(Duration::from_secs(15), workers.join_next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

fn exercise_real_loudness(
    runtime: tokio::runtime::Handle,
    video: &std::path::Path,
    instrumental: &std::path::Path,
    original: &[i32],
    accompaniment: &[i32],
) {
    use karaoke_core::{PitchTempoChange, PlayToken, Semitones, Tempo};
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};
    let mut player = MpvPlayer::new(
        runtime,
        MpvOptions {
            output: MpvOutput::Headless,
            ..MpvOptions::default()
        },
    );
    let token = PlayToken::new(1_u64);
    player.load(video, token).unwrap();
    assert_eq!(next_engine_event(&mut player), PlayerEvent::Loaded(token));
    assert!(player.primary_audio_selected().unwrap());
    player.set_loudness(Some(original)).unwrap();
    player
        .tune(PitchTempoChange::Pitch(Semitones::new(3_i8).unwrap()))
        .unwrap();
    player
        .tune(PitchTempoChange::Tempo(Tempo::new(125_u8).unwrap()))
        .unwrap();
    player.seek(Duration::from_millis(800)).unwrap();
    player.select_audio(Some(instrumental)).unwrap();
    player.set_loudness(Some(accompaniment)).unwrap();
    player
        .tune(PitchTempoChange::Pitch(Semitones::NEUTRAL))
        .unwrap();
    player.select_audio(None).unwrap();
    player.set_loudness(None).unwrap();
    player.set_loudness(Some(original)).unwrap();
    player.play().unwrap();
    loop {
        match next_engine_event(&mut player) {
            PlayerEvent::Ended(ended) => {
                assert_eq!(ended, token);
                break;
            }
            PlayerEvent::Error { .. } => panic!("leveling interrupted playback"),
            PlayerEvent::Loaded(_)
            | PlayerEvent::Position { .. }
            | PlayerEvent::Duration { .. }
            | PlayerEvent::SkipRequested(_) => {}
        }
    }
    player.stop().unwrap();
}

#[tokio::test]
#[ignore = "requires FFmpeg and mpv"]
async fn local_subtitles_load_without_selecting_an_unrelated_track() {
    use karaoke_core::{LyricOffset, PitchTempoChange, PlayToken, SubtitleChoice};
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || {
        let root = tempfile::tempdir().unwrap();
        make_video(root.path());
        let song = SongId::new("sample.mp4".into()).unwrap();
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        make_lyric_fixtures(root.path());
        let mut player = MpvPlayer::new(
            runtime,
            MpvOptions {
                output: MpvOutput::Headless,
                ..MpvOptions::default()
            },
        );
        let token = PlayToken::new(1);
        player
            .load_file(store.open_song(&song).unwrap(), token)
            .unwrap();
        assert_eq!(next_engine_event(&mut player), PlayerEvent::Loaded(token));
        let mut ids = Vec::new();
        for track in store.local_subtitles(&song).unwrap() {
            let (name, file) = track.unwrap();
            let result = player.add_local_subtitle(&name, &file);
            if name.contains(".fr.") {
                assert!(result.is_err());
            } else {
                ids.push(result.unwrap());
            }
        }
        assert_eq!(player.subtitles().unwrap().0.len(), 5);
        let choice = SubtitleChoice::new(ids[1]);
        player.tune(PitchTempoChange::Subtitle(choice)).unwrap();
        player
            .tune(PitchTempoChange::LyricOffset(
                choice,
                LyricOffset::new(-150).unwrap(),
            ))
            .unwrap();
        assert_eq!(player.subtitles().unwrap().1, choice);
        player.play().unwrap();
        loop {
            let event = next_engine_event(&mut player);
            if matches!(event, PlayerEvent::Ended(_) | PlayerEvent::Error { .. }) {
                assert_eq!(event, PlayerEvent::Ended(token));
                break;
            }
        }
        player.stop().unwrap();
    })
    .await
    .unwrap();
}

fn make_lyric_fixtures(root: &std::path::Path) {
    fs::write(
        root.join("sample.srt"),
        "1\n00:00:00,000 --> 00:00:00,900\n歌詞\n",
    )
    .unwrap();
    fs::write(
        root.join("sample.en.lrc"),
        "[00:00.00]Hello\n[00:00.70]World\n",
    )
    .unwrap();
    fs::write(root.join("sample.fr.srt"), "invalid").unwrap();
    fs::write(
        root.join("sample.ja.vtt"),
        "WEBVTT\n\n00:00.000 --> 00:00.900\n歌詞\n",
    )
    .unwrap();
    let ass = "[Script Info]\nScriptType: v4.00+\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,12,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,1,0,2,10,10,10,1\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:00.90,Default,,0,0,0,,歌詞\n";
    fs::write(root.join("sample.ko.ass"), ass).unwrap();
    fs::write(root.join("sample.zh.ssa"), ass).unwrap();
}

#[tokio::test]
#[ignore = "requires mpv, FFmpeg and local IPC support"]
async fn real_mpv_accepts_a_room_notice_beside_the_join_qr() {
    use karaoke_core::{ClientId, PlayToken};
    use karaoke_player::{MpvPlayer, Player, PlayerEvent};

    use crate::tv_notices::{Notice, Place, drawing};
    let runtime = tokio::runtime::Handle::current();
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || {
        let root = tempfile::tempdir().unwrap();
        make_video(root.path());
        let mut player = MpvPlayer::new(
            runtime,
            MpvOptions {
                output: MpvOutput::Headless,
                ..MpvOptions::default()
            },
        );
        let token = PlayToken::new(1);
        player.load(&root.path().join("sample.mp4"), token).unwrap();
        assert_eq!(next_engine_event(&mut player), PlayerEvent::Loaded(token));
        let qr = crate::web::join_qr_overlay("http://192.0.2.2:8787")
            .unwrap()
            .unwrap();
        player.set_join_qr(Some(&qr)).unwrap();
        let notice = drawing(&Notice::Added {
            singer: ClientId::new(1),
            name: "Mei".to_owned(),
            count: 1,
            title: "海阔天空 {test}".to_owned(),
            place: Place::InLine(2),
        });
        player.set_notice(Some(&notice)).unwrap();
        player.play().unwrap();
        player.set_notice(None).unwrap();
        loop {
            match next_engine_event(&mut player) {
                PlayerEvent::Ended(ended) => {
                    assert_eq!(ended, token, "the song reaches its own end");
                    break;
                }
                PlayerEvent::Error { .. } => panic!("the notice disrupted playback"),
                PlayerEvent::Loaded(_)
                | PlayerEvent::Position { .. }
                | PlayerEvent::Duration { .. }
                | PlayerEvent::SkipRequested(_) => {}
            }
        }
        player.stop().unwrap();
    });
    timeout(Duration::from_secs(25), tasks.join_next())
        .await
        .expect("playback with a notice is bounded")
        .expect("mpv test task was spawned")
        .expect("mpv test task succeeds");
}
