use std::{collections::BTreeSet, path::Path, time::Duration};

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_player::{Player, PlayerEvent};
use karaoke_protocol::{Intent, ServerMessage, SessionToken, WireInstrumentalStatus, WireRole};
use karaoke_testkit::FakePlayer;
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;

use super::{ConnectionId, OUTBOUND_CAPACITY, ReceiptRequest, Session};
use crate::{player_worker::Desired, separator_worker::Preparation};

fn connect(
    session: &mut Session,
    role: WireRole,
    token: Option<SessionToken>,
) -> (
    ConnectionId,
    Option<SessionToken>,
    mpsc::Receiver<ServerMessage>,
) {
    let (sender, mut receiver) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, token, sender, CancellationToken::new())
        .expect("connect");
    let ServerMessage::Welcome { token, .. } = receiver.try_recv().expect("welcome") else {
        panic!("expected welcome");
    };
    assert!(matches!(
        receiver.try_recv(),
        Ok(ServerMessage::Snapshot { .. })
    ));
    (id, token, receiver)
}

fn send(session: &mut Session, client: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        client,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn add(session: &mut Session, guest: ConnectionId, id: u64, song: &str) {
    send(
        session,
        guest,
        id,
        Intent::AddToQueue {
            song_id: song.to_owned(),
        },
    );
}

// The fake separator holds the claimed job until the test supplies its outcome.
struct FakeSeparator(mpsc::Receiver<SongId>);

impl FakeSeparator {
    fn take(&mut self, expected: &str) -> SongId {
        let song = self.0.try_recv().expect("separator received a job");
        assert_eq!(song.as_str(), expected);
        self.assert_idle();
        song
    }

    fn assert_idle(&mut self) {
        assert!(self.0.try_recv().is_err(), "only one job can be claimed");
    }
}

#[test]
fn guest_requests_prioritize_current_then_latest_pending_order_and_reconnect_with_shared_status() {
    use WireInstrumentalStatus::{Failed, Preparing, Ready};
    let names = ["A.mp4", "B.mp4", "C.mp4", "D.mp4", "Unused.mp4"];
    let mut session = Session::new(
        names
            .into_iter()
            .map(|name| SongId::new(name.to_owned()).expect("fixture"))
            .collect(),
    );
    let (work, receiver) = mpsc::channel(1);
    let mut fake = FakeSeparator(receiver);
    session.configure_separator(work);
    let (desired, mut player) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (guest, token, mut live) = connect(&mut session, WireRole::Guest, None);
    let (host, host_token, _host_frames) = connect(&mut session, WireRole::Host, None);
    fake.assert_idle();

    add(&mut session, guest, 1, "A.mp4");
    let a = fake.take("A.mp4");
    queue_requests_and_pause(&mut session, guest, host);
    fake.assert_idle();

    let playback = session.state.clone();
    player.borrow_and_update();
    session.instrumental_finished(a, Preparation::Failed);
    assert_eq!(
        session.state, playback,
        "separator failure cannot modify playback or the queue"
    );
    assert!(
        !player.has_changed().expect("player still connected"),
        "no new player instruction"
    );
    let b = fake.take("B.mp4");
    assert_update(&mut live, "A.mp4", Failed);
    session.disconnect(guest);
    session.disconnect(host);

    session.instrumental_finished(b, Preparation::Ready);
    let d = fake.take("D.mp4");
    session.instrumental_finished(d, Preparation::Failed);
    let c = fake.take("C.mp4");
    let expected = [
        ("A.mp4", Failed),
        ("B.mp4", Ready),
        ("C.mp4", Preparing),
        ("D.mp4", Failed),
    ];
    for (role, connection_token) in [(WireRole::Guest, token), (WireRole::Host, host_token)] {
        assert_reconnect(&mut session, role, connection_token, expected);
    }
    session.instrumental_finished(c, Preparation::Ready);
    fake.assert_idle();
    assert_eq!(session.state, playback);
}

fn queue_requests_and_pause(session: &mut Session, guest: ConnectionId, host: ConnectionId) {
    for (id, song) in [
        (2, "B.mp4"),
        (3, "C.mp4"),
        (4, "D.mp4"),
        (5, "B.mp4"),
        (6, "C.mp4"),
    ] {
        add(session, guest, id, song);
    }
    send(session, guest, 7, Intent::Skip);
    let current = session.state.current().expect("B loads");
    assert_eq!(current.entry.song.as_str(), "B.mp4");
    let mut player = FakePlayer::default();
    let source = Path::new(current.entry.song.as_str());
    player.set_duration(source.to_path_buf(), Duration::from_secs(30));
    player
        .load(source, current.play_token)
        .expect("fake playback load");
    let Some(PlayerEvent::Loaded(token)) = player.next_event() else {
        panic!("fake playback ready");
    };
    session.player_observed(PlaybackObservation::Loaded(token));
    send(session, guest, 8, Intent::Pause);
    send(
        session,
        host,
        1,
        Intent::Reorder {
            entry: 4,
            after: None,
        },
    );
}

fn assert_update(
    frames: &mut mpsc::Receiver<ServerMessage>,
    id: &str,
    expected: WireInstrumentalStatus,
) {
    assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(
        frame, ServerMessage::InstrumentalChanged { song_id, status, .. } if song_id == id && status == expected
    )));
}

fn assert_reconnect(
    session: &mut Session,
    role: WireRole,
    token: Option<SessionToken>,
    expected: [(&str, WireInstrumentalStatus); 4],
) {
    let (_, _, mut frames) = connect(session, role, token);
    let ServerMessage::Instrumentals { songs, .. } = frames.try_recv().expect("shared status")
    else {
        panic!("expected instrumental snapshot");
    };
    assert_eq!(
        songs,
        expected
            .into_iter()
            .map(|(id, status)| (id.to_owned(), status))
            .collect()
    );
}

#[test]
fn shared_audio_preference_survives_an_unready_song() {
    use crate::player_worker::Mode;
    use karaoke_protocol::WireAudioMode::Instrumental;

    let a = SongId::new("A.mp4".to_owned()).expect("fixture");
    let mut session = Session::new([a, SongId::new("B.mp4".into()).expect("fixture")].into());
    let (work, jobs) = mpsc::channel(1);
    let mut separator = FakeSeparator(jobs);
    session.configure_separator(work);
    let (audio, mut switches) = mpsc::channel(1);
    session.configure_audio(audio);
    let (desired, player) = watch::channel(Desired::default());
    session.player = Some(desired);
    let (guest, _, mut frames) = connect(&mut session, WireRole::Guest, None);
    let track = || player.borrow().track.clone().expect("desired load");

    add(&mut session, guest, 1, "A.mp4");
    assert_eq!(track().mode, Mode::Loading);
    let first = track().token;
    session.instrumental_finished(separator.take("A.mp4"), Preparation::Ready);
    session.player_observed(PlaybackObservation::Loaded(first));
    send(
        &mut session,
        guest,
        2,
        Intent::SelectAudio {
            play_token: first.get(),
            mode: Instrumental,
        },
    );
    assert_eq!(
        switches.try_recv().expect("manual switch").mode,
        Instrumental
    );
    session.audio_finished(first, Instrumental, true);

    add(&mut session, guest, 3, "B.mp4");
    add(&mut session, guest, 4, "A.mp4");
    session.player_observed(PlaybackObservation::Ended(first));
    assert_eq!(track().mode, Mode::Loading);
    let fallback = track().token;
    session.instrumental_finished(separator.take("B.mp4"), Preparation::Ready);
    assert_eq!(
        track().mode,
        Mode::Loading,
        "late readiness must not change this load"
    );
    session.player_observed(PlaybackObservation::Loaded(fallback));
    finish_automatic_switch(&mut session, (&mut switches, &mut frames), fallback);
    session.player_observed(PlaybackObservation::Ended(fallback));
    let ready = track().token;
    assert_eq!(track().mode, Mode::LoadingInstrumental);
    session.startup_audio_loaded(fallback, Instrumental);
    assert_eq!(
        track().mode,
        Mode::LoadingInstrumental,
        "stale result cannot start the new load"
    );
    session.startup_audio_loaded(ready, Instrumental);
    assert_eq!(track().mode, Mode::Playing);
    assert_audio(&mut frames, ready.get(), Instrumental, false);
    let (_, _, mut reconnected) = connect(&mut session, WireRole::Host, None);
    assert_audio(&mut reconnected, ready.get(), Instrumental, false);

    assert_original_startup_fallback_can_reset_preference(&mut session, guest, &track);
}

fn assert_original_startup_fallback_can_reset_preference(
    session: &mut Session,
    guest: ConnectionId,
    track: &impl Fn() -> crate::player_worker::Selection,
) {
    use crate::player_worker::Mode;
    use karaoke_protocol::WireAudioMode::Original;

    send(session, guest, 5, Intent::Restart);
    assert_eq!(track().mode, Mode::LoadingInstrumental);
    session.startup_audio_loaded(track().token, Original);
    send(session, guest, 6, Intent::Restart);
    assert_eq!(
        track().mode,
        Mode::LoadingInstrumental,
        "cache failure retains the preference"
    );
    let restarted = track().token;
    session.startup_audio_loaded(restarted, Original);
    send(
        session,
        guest,
        7,
        Intent::SelectAudio {
            play_token: restarted.get(),
            mode: Original,
        },
    );
    send(session, guest, 8, Intent::Restart);
    assert_eq!(
        track().mode,
        Mode::Loading,
        "explicit Original replaces the preference"
    );
}

#[test]
fn shared_audio_requires_readiness_and_confirmation_for_the_current_load() {
    use karaoke_protocol::{
        WireAudioMode::{Instrumental, Original},
        WireRejection,
    };

    let song = SongId::new("A.mp4".to_owned()).expect("fixture");
    let mut session = Session::new(std::iter::once(song.clone()).collect());
    let (work, mut jobs) = mpsc::channel(1);
    session.configure_separator(work);
    let (audio, mut switches) = mpsc::channel(1);
    session.configure_audio(audio);
    let (guest, token, mut guest_frames) = connect(&mut session, WireRole::Guest, None);
    let (other, _, mut other_frames) = connect(&mut session, WireRole::Guest, None);
    let (host, _, mut host_frames) = connect(&mut session, WireRole::Host, None);
    add(&mut session, guest, 1, "A.mp4");
    add(&mut session, guest, 2, "A.mp4");
    let generation = session.state.current().expect("first load").play_token;
    let select = |mode| Intent::SelectAudio {
        play_token: generation.get(),
        mode,
    };
    session.player_observed(PlaybackObservation::Loaded(generation));
    send(&mut session, guest, 3, Intent::Pause);
    assert_audio(&mut guest_frames, generation.get(), Original, false);

    assert_eq!(jobs.try_recv().expect("job"), song);
    session.instrumental_finished(song, Preparation::Ready);
    assert!(switches.try_recv().is_err());

    send(&mut session, guest, 5, select(Instrumental));
    send(&mut session, other, 1, select(Original));
    assert_rejected(&mut other_frames, 1, WireRejection::Busy);
    assert_audio(&mut guest_frames, generation.get(), Original, true);
    assert_eq!(switches.try_recv().expect("one switch").mode, Instrumental);
    let paused = session.state.clone();
    session.audio_finished(generation, Instrumental, false);
    assert_audio(&mut other_frames, generation.get(), Original, false);
    assert!(std::iter::from_fn(|| guest_frames.try_recv().ok()).any(|frame| matches!(
        frame, ServerMessage::AudioSwitchFailed { play_token, .. } if play_token == generation.get()
    )));
    assert_eq!(session.state, paused);

    send(&mut session, other, 2, select(Instrumental));
    assert_eq!(switches.try_recv().expect("retry").mode, Instrumental);
    session.audio_finished(generation, Instrumental, true);
    assert_audio(&mut guest_frames, generation.get(), Instrumental, false);
    assert_audio(&mut host_frames, generation.get(), Instrumental, false);
    let (_, _, mut reconnected) = connect(&mut session, WireRole::Guest, token);
    assert_audio(&mut reconnected, generation.get(), Instrumental, false);
    assert_eq!(session.state, paused);

    send(&mut session, host, 1, select(Original));
    assert_eq!(switches.try_recv().expect("host switch").mode, Original);
    session.audio_finished(generation, Original, true);
    assert_audio(&mut guest_frames, generation.get(), Original, false);

    assert_new_load_resets_audio(
        &mut session,
        (guest, host),
        generation,
        &mut switches,
        (&mut guest_frames, &mut other_frames),
    );
}

fn assert_new_load_resets_audio(
    session: &mut Session,
    (guest, host): (ConnectionId, ConnectionId),
    generation: karaoke_core::PlayToken,
    switches: &mut mpsc::Receiver<crate::player_worker::AudioRequest>,
    (guest_frames, other_frames): (
        &mut mpsc::Receiver<ServerMessage>,
        &mut mpsc::Receiver<ServerMessage>,
    ),
) {
    use karaoke_protocol::{
        WireAudioMode::{Instrumental, Original},
        WireRejection,
    };

    let select = |mode| Intent::SelectAudio {
        play_token: generation.get(),
        mode,
    };
    send(session, guest, 6, select(Instrumental));
    assert_eq!(switches.try_recv().expect("in flight").token, generation);
    send(session, host, 2, Intent::Restart);
    let restarted = session.state.current().expect("restarted load").play_token;
    session.audio_finished(generation, Instrumental, true);
    session.player_observed(PlaybackObservation::Loaded(restarted));
    send(session, guest, 7, select(Instrumental));
    assert_rejected(guest_frames, 7, WireRejection::Stale);
    assert_audio(other_frames, restarted.get(), Original, false);
    assert!(switches.try_recv().is_err());

    send(
        session,
        guest,
        8,
        Intent::SelectAudio {
            play_token: restarted.get(),
            mode: Instrumental,
        },
    );
    assert_eq!(switches.try_recv().expect("in flight").token, restarted);
    send(session, host, 3, Intent::Skip);
    let skipped = session.state.current().expect("second entry").play_token;
    session.audio_finished(restarted, Instrumental, true);
    assert_audio(other_frames, skipped.get(), Original, false);
    assert!(switches.try_recv().is_err());
}

fn assert_rejected(
    frames: &mut mpsc::Receiver<ServerMessage>,
    id: u64,
    expected: karaoke_protocol::WireRejection,
) {
    assert!(std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(
        frame, ServerMessage::Rejected { command_id, reason, .. } if command_id == id && reason == expected
    )));
}

fn assert_audio(
    frames: &mut mpsc::Receiver<ServerMessage>,
    token: u64,
    expected: karaoke_protocol::WireAudioMode,
    pending: bool,
) {
    let audio = std::iter::from_fn(|| frames.try_recv().ok())
        .filter_map(|frame| {
            if let ServerMessage::AudioSelection {
                play_token,
                mode,
                switching,
                ..
            } = frame
            {
                Some((play_token, mode, switching))
            } else {
                None
            }
        })
        .last();
    assert_eq!(audio, Some((token, expected, pending)));
}

fn finish_automatic_switch(
    session: &mut Session,
    (switches, frames): (
        &mut mpsc::Receiver<crate::player_worker::AudioRequest>,
        &mut mpsc::Receiver<ServerMessage>,
    ),
    token: karaoke_core::PlayToken,
) {
    assert_audio(
        frames,
        token.get(),
        karaoke_protocol::WireAudioMode::Original,
        true,
    );
    let request = switches.try_recv().expect("automatic switch");
    assert_eq!(
        (request.token, request.mode),
        (token, karaoke_protocol::WireAudioMode::Instrumental)
    );
    session.audio_finished(token, request.mode, true);
}

type AudioState = (
    karaoke_protocol::WireAudioMode,
    karaoke_protocol::WireAudioMode,
    bool,
);

fn audio_preference(frames: &mut mpsc::Receiver<ServerMessage>) -> Option<AudioState> {
    std::iter::from_fn(|| frames.try_recv().ok())
        .filter_map(|frame| {
            if let ServerMessage::AudioSelection {
                mode,
                preference,
                switching,
                ..
            } = frame
            {
                Some((mode, preference, switching))
            } else {
                None
            }
        })
        .last()
}

struct Preparing {
    session: Session,
    song: SongId,
    generation: karaoke_core::PlayToken,
    guest: ConnectionId,
    switches: mpsc::Receiver<crate::player_worker::AudioRequest>,
    frames: mpsc::Receiver<ServerMessage>,
    _jobs: mpsc::Receiver<SongId>,
}

/// One guest is singing A.mp4 while its instrumental is being prepared.
fn preparing() -> Preparing {
    let song = SongId::new("A.mp4".to_owned()).expect("fixture");
    let mut session = Session::new(std::iter::once(song.clone()).collect());
    let (work, mut jobs) = mpsc::channel(1);
    session.configure_separator(work);
    let (audio, switches) = mpsc::channel(1);
    session.configure_audio(audio);
    let (guest, _, frames) = connect(&mut session, WireRole::Guest, None);
    add(&mut session, guest, 1, "A.mp4");
    let generation = session.state.current().expect("load").play_token;
    session.player_observed(PlaybackObservation::Loaded(generation));
    assert_eq!(jobs.try_recv().expect("job"), song);
    Preparing {
        session,
        song,
        generation,
        guest,
        switches,
        frames,
        _jobs: jobs,
    }
}

#[test]
fn a_preferred_instrumental_switches_once_when_it_becomes_ready() {
    use karaoke_protocol::WireAudioMode::{Instrumental, Original};

    let Preparing {
        mut session,
        song,
        generation,
        guest,
        mut switches,
        frames: mut guest_frames,
        ..
    } = preparing();
    let (other, _, mut other_frames) = connect(&mut session, WireRole::Guest, None);
    let select = |mode| Intent::SelectAudio {
        play_token: generation.get(),
        mode,
    };

    send(&mut session, guest, 2, select(Instrumental));
    assert!(
        !std::iter::from_fn(|| guest_frames.try_recv().ok())
            .any(|frame| matches!(frame, ServerMessage::Rejected { .. })),
        "a preparing instrumental is remembered, not rejected"
    );
    assert_eq!(
        audio_preference(&mut other_frames),
        Some((Original, Instrumental, false)),
        "everyone sees that the room will switch"
    );
    assert!(switches.try_recv().is_err(), "nothing to switch to yet");

    session.instrumental_finished(song, Preparation::Ready);
    let request = switches.try_recv().expect("automatic switch");
    assert_eq!((request.token, request.mode), (generation, Instrumental));
    assert_eq!(
        audio_preference(&mut other_frames),
        Some((Original, Instrumental, true))
    );

    session.audio_finished(generation, Instrumental, false);
    assert!(
        !std::iter::from_fn(|| guest_frames.try_recv().ok())
            .any(|frame| matches!(frame, ServerMessage::AudioSwitchFailed { .. })),
        "nobody asked for this switch, so nobody gets a failure notice"
    );
    session.switch_to_preferred_audio();
    assert!(switches.try_recv().is_err(), "a failed load is not retried");

    send(&mut session, other, 1, select(Original));
    assert_eq!(
        audio_preference(&mut guest_frames),
        Some((Original, Original, false)),
        "choosing Original turns the automatic switch off"
    );
}

#[test]
fn a_failed_instrumental_cannot_be_preferred() {
    use karaoke_protocol::{WireAudioMode::Instrumental, WireRejection};

    let Preparing {
        mut session,
        song,
        generation,
        guest,
        mut frames,
        ..
    } = preparing();
    session.instrumental_finished(song, Preparation::Failed);
    send(
        &mut session,
        guest,
        2,
        Intent::SelectAudio {
            play_token: generation.get(),
            mode: Instrumental,
        },
    );
    assert_rejected(&mut frames, 2, WireRejection::AudioUnavailable);
}

#[test]
fn background_preparation_yields_next_slot_and_discovers_downloads() {
    use karaoke_library::{Catalog, Song};

    let (work, receiver) = mpsc::channel(1);
    let mut fake = FakeSeparator(receiver);
    let mut session = Session::new(BTreeSet::new());
    session.configure_separator(work);
    let (catalog, mut updates) = watch::channel(None);
    session.enable_background_preparation(catalog);
    session.library_scanned(Ok(crate::library_worker::Scanned {
        catalog: Catalog::new(
            ["A.mp4", "B.mp4", "C.mp4"]
                .into_iter()
                .map(|name| Song {
                    id: SongId::new(name.to_owned()).expect("fixture"),
                    title: name.to_owned(),
                })
                .collect(),
        ),
        warnings: Vec::new(),
    }));

    reconcile(&mut session, &mut updates, &[]);
    let a = fake.take("A.mp4");
    let (guest, _, _frames) = connect(&mut session, WireRole::Guest, None);
    add(&mut session, guest, 1, "C.mp4");
    assert!(session.publish_download_song(SongId::new("D.mp4".to_owned()).expect("fixture")));
    fake.assert_idle();
    session.instrumental_finished(a.clone(), Preparation::Ready);
    fake.assert_idle();
    reconcile(&mut session, &mut updates, &[a]);
    let c = fake.take("C.mp4");
    session.instrumental_finished(c, Preparation::Ready);
    let b = fake.take("B.mp4");
    session.instrumental_finished(b, Preparation::Failed);
    let d = fake.take("D.mp4");
    session.instrumental_finished(d, Preparation::Ready);
    fake.assert_idle();
}

fn reconcile(
    session: &mut Session,
    updates: &mut watch::Receiver<Option<crate::separator_worker::CatalogUpdate>>,
    ready: &[SongId],
) {
    use crate::separator_worker::Reconciled;

    let revision = updates
        .borrow_and_update()
        .as_ref()
        .expect("catalog update")
        .revision;
    session.instrumentals_reconciled(Reconciled {
        revision,
        ready: ready.iter().cloned().collect(),
        failed: BTreeSet::new(),
        available: true,
    });
}

#[test]
fn full_cache_keeps_ready_songs_and_waits_for_reconciliation_after_host_rescan() {
    use crate::separator_worker::Reconciled;

    let (work, receiver) = mpsc::channel(1);
    let mut fake = FakeSeparator(receiver);
    let (catalog, mut updates) = watch::channel(None);
    let (scan, mut scans) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.configure_separator(work);
    session.enable_background_preparation(catalog);
    session.library.configure(scan);
    let a = SongId::new("A.mp4".to_owned()).expect("fixture");
    assert!(session.publish_download_song(a.clone()));
    assert!(session.publish_download_song(SongId::new("B.mp4".to_owned()).expect("fixture")));
    reconcile(&mut session, &mut updates, std::slice::from_ref(&a));
    let b = fake.take("B.mp4");
    session.instrumental_finished(b, Preparation::WaitingForSpace);
    let (guest, _, _frames) = connect(&mut session, WireRole::Guest, None);
    add(&mut session, guest, 1, "B.mp4");
    fake.assert_idle();
    let (_, _, mut frames) = connect(&mut session, WireRole::Guest, None);
    let ServerMessage::Instrumentals { songs, .. } = frames.try_recv().expect("shared status")
    else {
        panic!("expected instrumental snapshot");
    };
    assert_eq!(songs.get("A.mp4"), Some(&WireInstrumentalStatus::Ready));
    assert!(!songs.contains_key("B.mp4"));

    let (host, _, _frames) = connect(&mut session, WireRole::Host, None);
    send(&mut session, host, 1, Intent::RescanLibrary);
    scans.try_recv().expect("host requested rescan");
    let previous = updates.borrow().as_ref().expect("catalog update").revision;
    assert!(session.publish_library_change(Some(&a), None));
    let update = updates.borrow().clone().expect("catalog update");
    assert_eq!(update.retry, 1);
    session.instrumentals_reconciled(Reconciled {
        revision: previous,
        ready: BTreeSet::from([a]),
        failed: BTreeSet::new(),
        available: true,
    });
    fake.assert_idle();
    reconcile(&mut session, &mut updates, &[]);
    fake.take("B.mp4");
}
