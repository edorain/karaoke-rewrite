use super::*;
use crate::{
    actor::{ConnectionId, ReceiptRequest},
    library_worker::Scanned,
};
use karaoke_jobs::Loudness;
use karaoke_library::{ScanReport, Song};
use karaoke_protocol::Intent;
use tokio_util::sync::CancellationToken;

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (id, frames)
}

fn send(session: &mut Session, connection: ConnectionId, id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id: id,
            expected_revision: None,
            command,
        },
    );
}

fn frames(receiver: &mut mpsc::Receiver<ServerMessage>) -> Vec<ServerMessage> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

fn scan(session: &mut Session, songs: &[&str]) {
    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs: songs
            .iter()
            .map(|song| Song {
                id: SongId::new((*song).to_owned()).unwrap(),
                title: (*song).to_owned(),
            })
            .collect(),
        warnings: Vec::new(),
    })));
}

#[test]
fn host_bypass_is_session_scoped_and_guest_cannot_change_it() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (player, plans) = watch::channel(Plan::default());
    session.normalization.player = Some(player);
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    assert!(
        frames(&mut host_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::Normalization { enabled: true, .. }))
    );
    assert!(
        !frames(&mut guest_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::Normalization { .. }))
    );
    send(
        &mut session,
        guest,
        1_u64,
        Intent::SetNormalization { enabled: false },
    );
    assert!(frames(&mut guest_frames).iter().any(|frame| matches!(
        frame,
        ServerMessage::Rejected {
            reason: WireRejection::Forbidden,
            ..
        }
    )));
    send(
        &mut session,
        host,
        2_u64,
        Intent::SetNormalization { enabled: false },
    );
    assert!(
        frames(&mut host_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::Normalization { enabled: false, .. }))
    );
    let (_, mut second_host) = join(&mut session, WireRole::Host);
    assert!(
        frames(&mut second_host)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::Normalization { enabled: false, .. }))
    );
    assert_eq!(*plans.borrow(), Plan::default());
    send(
        &mut session,
        host,
        3_u64,
        Intent::SetNormalization { enabled: true },
    );
    assert!(
        frames(&mut second_host)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::Normalization { enabled: true, .. }))
    );
}

fn example_analysis() -> Analysis {
    let metadata = tempfile::tempfile().unwrap().metadata().unwrap();
    let version = SourceVersion::from(&metadata);
    Analysis {
        source: version,
        audio: version,
        measurements: Arc::new(Loudness {
            integrated_tenths: -180_i32,
            range_tenths: 30_i32,
            peak_tenths: Some(-20_i32),
            gains: vec![0_i32],
            waveform: Vec::new(),
        }),
    }
}

#[test]
fn queued_song_gets_priority_and_stale_analysis_cannot_apply() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    let (player, plans) = watch::channel(Plan::default());
    session.normalization.worker = Some(worker);
    session.normalization.player = Some(player);
    scan(&mut session, &["a.mp4", "b.mp4", "z.mp4"]);
    let first = jobs.try_recv().unwrap();
    assert_eq!(first.song.as_str(), "a.mp4");
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    send(
        &mut session,
        guest,
        1_u64,
        Intent::AddToQueue {
            song_id: "z.mp4".into(),
        },
    );
    session.loudness_finished(&first, None);
    let priority = jobs.try_recv().unwrap();
    assert_eq!(priority.song.as_str(), "z.mp4");
    scan(&mut session, &["z.mp4"]);
    let analysis = example_analysis();
    session.loudness_finished(&priority, Some(analysis.clone()));
    assert!(
        plans
            .borrow()
            .selection
            .as_ref()
            .unwrap()
            .original
            .is_none()
    );
    let current = jobs.try_recv().unwrap();
    assert_eq!(current.song.as_str(), "z.mp4");
    session.loudness_finished(&current, Some(analysis));
    assert!(
        plans
            .borrow()
            .selection
            .as_ref()
            .unwrap()
            .original
            .is_some()
    );
    assert!(!frames(&mut guest_frames).iter().any(|frame| matches!(
        frame,
        ServerMessage::LoudnessCatalog { .. }
            | ServerMessage::LoudnessChanged { .. }
            | ServerMessage::Normalization { .. }
    )));
}
#[test]
fn rescan_revalidates_active_audio_without_dropping_its_envelope() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    let (player, plans) = watch::channel(Plan::default());
    session.normalization.worker = Some(worker);
    session.normalization.player = Some(player);
    scan(&mut session, &["active.mp4"]);
    let (guest, _frames) = join(&mut session, WireRole::Guest);
    send(
        &mut session,
        guest,
        1_u64,
        Intent::AddToQueue {
            song_id: "active.mp4".into(),
        },
    );
    let analysis = example_analysis();
    session.loudness_finished(&jobs.try_recv().unwrap(), Some(analysis.clone()));
    let before = plans.borrow().clone();
    assert!(before.selection.as_ref().unwrap().original.is_some());
    scan(&mut session, &["active.mp4", "new.mp4"]);
    assert_eq!(
        *plans.borrow(),
        before,
        "a catalog update must not remove active leveling while rechecking"
    );
    let recheck = jobs.try_recv().unwrap();
    assert_eq!(recheck.song.as_str(), "active.mp4");
    session.loudness_finished(&recheck, Some(analysis));
    assert_eq!(*plans.borrow(), before);
    assert_eq!(jobs.try_recv().unwrap().song.as_str(), "new.mp4");
}
#[test]
fn source_mismatch_reanalyzes_the_current_variant_without_rescan() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    let (player, plans) = watch::channel(Plan::default());
    session.normalization.worker = Some(worker);
    session.normalization.player = Some(player);
    scan(&mut session, &["active.mp4"]);
    let (guest, _frames) = join(&mut session, WireRole::Guest);
    send(
        &mut session,
        guest,
        1_u64,
        Intent::AddToQueue {
            song_id: "active.mp4".into(),
        },
    );
    let analysis = example_analysis();
    session.loudness_finished(&jobs.try_recv().unwrap(), Some(analysis.clone()));
    let current = session.state.current().unwrap();
    let token = current.play_token;
    session.normalization.results.insert(
        (current.entry.song.clone(), WireAudioMode::Instrumental),
        Record {
            revision: session.state.catalog_revision().unwrap(),
            analysis: Some(Arc::new(analysis.clone())),
        },
    );
    session.update_normalization();
    let expected = (analysis.source, analysis.audio);
    session.refresh_loudness(
        PlayToken::new(0_u64),
        WireAudioMode::Original,
        expected,
        true,
    );
    assert!(jobs.try_recv().is_err());
    let before = plans.borrow().selection.clone().unwrap();
    assert!(before.instrumental.is_some());
    session.refresh_loudness(token, WireAudioMode::Original, expected, true);
    assert_eq!(jobs.try_recv().unwrap().song.as_str(), "active.mp4");
    let after = plans.borrow().selection.clone().unwrap();
    assert!(
        after.instrumental.is_none(),
        "source replacement invalidates the instrumental measurement too"
    );
    assert!(after.original.is_none());
}

fn install_instrumental_levels(session: &mut Session) {
    let key = (
        SongId::new("a.mp4".into()).unwrap(),
        WireAudioMode::Instrumental,
    );
    session.normalization.results.insert(
        key.clone(),
        Record {
            revision: session.state.catalog_revision().unwrap(),
            analysis: Some(Arc::new(example_analysis())),
        },
    );
    session
        .normalization
        .levels
        .insert(key, Arc::new(vec![-330_i32]));
}

#[test]
fn advanced_parameters_are_host_only_and_reuse_raw_measurements() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    let (player, plans) = watch::channel(Plan::default());
    session.normalization.worker = Some(worker);
    session.normalization.player = Some(player);
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    scan(&mut session, &["a.mp4"]);
    send(
        &mut session,
        guest,
        1,
        Intent::AddToQueue {
            song_id: "a.mp4".into(),
        },
    );
    session.raw_loudness_finished(
        &jobs.try_recv().unwrap(),
        Some((example_analysis(), Arc::new(vec![-100_i32]))),
    );
    install_instrumental_levels(&mut session);
    let intent = Intent::SetNormalizationParameter {
        parameter: NormalizationParameter::Target,
        value: -240_i32,
    };
    send(&mut session, guest, 2, intent.clone());
    assert!(frames(&mut guest_frames).iter().any(|frame| matches!(
        frame,
        ServerMessage::Rejected {
            reason: WireRejection::Forbidden,
            ..
        }
    )));
    send(&mut session, host, 1, intent);
    assert!(jobs.try_recv().is_err());
    let selection = plans.borrow().selection.clone().unwrap();
    assert_eq!(
        selection.original.unwrap().measurements.gains,
        vec![-12_000_i32]
    );
    assert_eq!(
        selection.instrumental.unwrap().measurements.gains,
        vec![6_000_i32]
    );
    assert_eq!(selection.settings.target, -240_i32);
    assert!(frames(&mut host_frames).iter().any(|frame| matches!(frame, ServerMessage::NormalizationSettings { settings, .. } if settings.target == -240_i32)));
    let (_, mut other) = join(&mut session, WireRole::Host);
    assert!(frames(&mut other).iter().any(|frame| matches!(frame, ServerMessage::NormalizationSettings { settings, .. } if settings.target == -240_i32)));
    send(&mut session, host, 2, Intent::ResetNormalization);
    assert_eq!(
        plans.borrow().selection.as_ref().unwrap().settings,
        NormalizationSettings::default()
    );
    assert!(frames(&mut other).iter().any(|frame| matches!(frame, ServerMessage::NormalizationSettings { settings, .. } if *settings == NormalizationSettings::default())));
    assert!(
        !frames(&mut guest_frames)
            .iter()
            .any(|frame| matches!(frame, ServerMessage::NormalizationSettings { .. }))
    );
}

#[test]
fn rapid_parameter_reset_ignores_older_player_confirmations() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (player, plans) = watch::channel(Plan::default());
    session.normalization.player = Some(player);
    scan(&mut session, &["a.mp4"]);
    let (host, _frames) = join(&mut session, WireRole::Host);
    send(
        &mut session,
        host,
        1,
        Intent::AddToQueue {
            song_id: "a.mp4".into(),
        },
    );
    let before = plans.borrow().selection.clone().unwrap();
    send(
        &mut session,
        host,
        2,
        Intent::SetNormalizationParameter {
            parameter: NormalizationParameter::Peak,
            value: -60_i32,
        },
    );
    send(&mut session, host, 3, Intent::ResetNormalization);
    let latest = plans.borrow().selection.clone().unwrap();
    assert_eq!(before.settings, latest.settings);
    assert_ne!(before.settings_revision, latest.settings_revision);
    session.loudness_message(LoudnessMessage::Applied(
        before.token,
        WireAudioMode::Original,
        true,
        before.settings_revision,
    ));
    assert!(!session.normalization.active);
    session.loudness_message(LoudnessMessage::Applied(
        latest.token,
        WireAudioMode::Original,
        true,
        latest.settings_revision,
    ));
    assert!(session.normalization.active);
}

fn outlined(peaks: Vec<u8>) -> Analysis {
    let mut analysis = example_analysis();
    analysis.measurements = Arc::new(Loudness {
        waveform: peaks,
        ..(*analysis.measurements).clone()
    });
    analysis
}

type Outline = (u64, WireAudioMode, Vec<u8>);

fn waveforms(receiver: &mut mpsc::Receiver<ServerMessage>) -> Vec<Outline> {
    frames(receiver)
        .into_iter()
        .filter_map(|frame| {
            if let ServerMessage::Waveform {
                play_token,
                mode,
                peaks,
                ..
            } = frame
            {
                Some((play_token, mode, peaks))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn current_song_waveform_reaches_both_roles_once_its_duration_is_known() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    session.normalization.worker = Some(worker);
    let (seek, _requests) = mpsc::channel(1);
    session.seek.worker = Some(seek);
    scan(&mut session, &["a.mp4", "b.mp4"]);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    let library_first = jobs.try_recv().unwrap();
    assert_eq!(library_first.song.as_str(), "a.mp4");
    send(
        &mut session,
        guest,
        1_u64,
        Intent::AddToQueue {
            song_id: "b.mp4".into(),
        },
    );
    session.loudness_finished(&library_first, Some(outlined(vec![10_u8, 90_u8])));
    let current = jobs.try_recv().unwrap();
    assert_eq!(current.song.as_str(), "b.mp4");
    session.loudness_finished(&current, Some(outlined(vec![1_u8, 2_u8, 3_u8])));
    assert_eq!(
        waveforms(&mut guest_frames),
        Vec::<Outline>::new(),
        "an outline waits for the seek range and never names another song"
    );
    let token = session.state.current().unwrap().play_token;
    session.seek_duration(token, std::time::Duration::from_secs(20));
    let expected = vec![(token.get(), WireAudioMode::Original, vec![1_u8, 2_u8, 3_u8])];
    assert_eq!(waveforms(&mut guest_frames), expected);
    let (_, mut host_frames) = join(&mut session, WireRole::Host);
    assert_eq!(waveforms(&mut host_frames), expected);
}

#[test]
fn waveform_measured_during_playback_is_published_live_and_failures_send_none() {
    let mut session = Session::new(std::collections::BTreeSet::new());
    let (worker, mut jobs) = mpsc::channel(1);
    session.normalization.worker = Some(worker);
    let (seek, _requests) = mpsc::channel(1);
    session.seek.worker = Some(seek);
    scan(&mut session, &["a.mp4"]);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    send(
        &mut session,
        guest,
        1_u64,
        Intent::AddToQueue {
            song_id: "a.mp4".into(),
        },
    );
    let token = session.state.current().unwrap().play_token;
    session.seek_duration(token, std::time::Duration::from_secs(20));
    let job = jobs.try_recv().unwrap();
    session.loudness_finished(&job, None);
    assert_eq!(waveforms(&mut guest_frames), Vec::<Outline>::new());
    scan(&mut session, &["a.mp4"]);
    let recheck = jobs.try_recv().unwrap();
    session.loudness_finished(&recheck, Some(outlined(vec![0_u8, 100_u8])));
    assert_eq!(
        waveforms(&mut guest_frames),
        vec![(token.get(), WireAudioMode::Original, vec![0_u8, 100_u8])]
    );
}
