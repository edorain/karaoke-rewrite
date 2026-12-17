use std::collections::BTreeSet;

use karaoke_core::{PlaybackObservation, SongId};
use karaoke_jobs::JobStatus;
use karaoke_protocol::{Intent, ServerMessage, WireDownloadStatus, WireRejection, WireRole};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::super::{ConnectionId, OUTBOUND_CAPACITY, ReceiptRequest, Session};

#[path = "queue_tests.rs"]
mod queue_tests;

fn connect(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, mut frames) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .expect("join");
    while frames.try_recv().is_ok() {}
    (id, frames)
}

fn command(session: &mut Session, connection: ConnectionId, command_id: u64, command: Intent) {
    session.command(
        connection,
        ReceiptRequest {
            command_id,
            expected_revision: None,
            command,
        },
    );
}

fn start_playback(session: &mut Session, first: ConnectionId) {
    command(
        session,
        first,
        1,
        Intent::AddToQueue {
            song_id: "song.mp4".to_owned(),
        },
    );
    let token = session
        .state
        .playback()
        .current()
        .expect("loading track")
        .play_token;
    session.player_observed(PlaybackObservation::Loaded(token));
}

fn has_rejection(frames: &mut mpsc::Receiver<ServerMessage>, expected: WireRejection) -> bool {
    std::iter::from_fn(|| frames.try_recv().ok())
        .any(|frame| matches!(frame, ServerMessage::Rejected { reason, .. } if reason == expected))
}

#[test]
fn shared_download_failure_is_private_and_leaves_the_playing_track_intact() {
    let song = SongId::new("song.mp4".to_owned()).expect("fixture");
    let mut session = Session::new(BTreeSet::from([song]));
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (first, mut first_frames) = connect(&mut session, WireRole::Guest);
    let (second, mut second_frames) = connect(&mut session, WireRole::Guest);
    let (_host, mut host_frames) = connect(&mut session, WireRole::Host);
    start_playback(&mut session, first);
    for frames in [&mut first_frames, &mut second_frames, &mut host_frames] {
        while frames.try_recv().is_ok() {}
    }
    let before = session.state.clone();
    for connection in [first, second] {
        command(
            &mut session,
            connection,
            2,
            Intent::RequestDownload {
                url: "https://youtu.be/abcdefghij0".to_owned(),
            },
        );
    }
    let job = worker.try_recv().expect("download dispatched");
    assert!(worker.try_recv().is_err(), "one shared worker job");
    command(
        &mut session,
        second,
        3,
        Intent::CancelDownload {
            job_id: job.id.get(),
        },
    );
    assert!(
        has_rejection(&mut second_frames, WireRejection::Forbidden),
        "guest cancellation rejected"
    );
    assert!(!job.cancel.is_cancelled(), "worker still running");
    session.download_finished(job.id, JobStatus::Failed);
    assert_eq!(
        session.state, before,
        "failure leaves playback and library unchanged"
    );
    for frames in [&mut first_frames, &mut second_frames] {
        assert!(
            std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| matches!(
                frame,
                ServerMessage::DownloadStatus {
                    status: WireDownloadStatus::Failed,
                    ..
                }
            )),
            "each requester gets the outcome"
        );
    }
    assert!(
        std::iter::from_fn(|| host_frames.try_recv().ok())
            .all(|frame| matches!(frame, ServerMessage::DownloadQueue { .. })),
        "outcome is private to the requesters"
    );
}

#[test]
fn successful_download_is_reported_after_catalog_publication_and_restored_on_reconnect() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    let (scan, mut requests) = mpsc::channel(1);
    let (generation, _) = tokio::sync::watch::channel(0);
    session.downloads.configure(work);
    session.downloads.enable_scans(generation);
    session.library.configure(scan);
    let (first, mut frames) = connect(&mut session, WireRole::Guest);
    command(&mut session, first, 1, download_intent());
    let job = worker.try_recv().expect("download dispatched");
    let song = SongId::new("download.mp4".to_owned()).expect("valid fixture");
    session.download_installed(job.id, song);
    requests.try_recv().expect("request a catalog refresh");
    assert!(
        !session.accepts_scan(0),
        "an older scan cannot overwrite the new song"
    );
    assert!(
        session.accepts_scan(1),
        "a new scan reflects the installed file"
    );
    assert_catalog_before_success(&mut frames);
    let mut rejoined = reconnect(&mut session, first);
    assert!(
        has_status(&mut rejoined, WireDownloadStatus::Succeeded),
        "restore the latest outcome"
    );
    let page = session.library_page(&karaoke_protocol::LibraryQuery {
        q: Some("download".to_owned()),
        ..karaoke_protocol::LibraryQuery::default()
    });
    assert_eq!(page.songs.len(), 1, "download is searchable immediately");
}

fn assert_catalog_before_success(frames: &mut mpsc::Receiver<ServerMessage>) {
    assert!(
        matches!(
            frames.try_recv(),
            Ok(ServerMessage::DownloadStatus {
                status: WireDownloadStatus::Pending,
                ..
            })
        ),
        "pending first"
    );
    assert!(
        matches!(
            frames.try_recv(),
            Ok(ServerMessage::DownloadStatus {
                status: WireDownloadStatus::Running,
                ..
            })
        ),
        "running before publication"
    );
    assert!(
        matches!(frames.try_recv(), Ok(ServerMessage::Accepted { .. })),
        "private command receipt"
    );
    assert!(
        matches!(frames.try_recv(), Ok(ServerMessage::Event { .. })),
        "publish the catalog revision before success"
    );
    assert!(
        has_status(frames, WireDownloadStatus::Succeeded),
        "success follows catalog publication"
    );
}

fn download_intent() -> Intent {
    Intent::RequestDownload {
        url: "https://youtu.be/abcdefghij0".to_owned(),
    }
}

fn reconnect(session: &mut Session, connection: ConnectionId) -> mpsc::Receiver<ServerMessage> {
    let token = session
        .tokens
        .keys()
        .copied()
        .next()
        .expect("session token");
    session.disconnect(connection);
    let (outbound, rejoined) = mpsc::channel(OUTBOUND_CAPACITY);
    session
        .join(
            WireRole::Guest,
            Some(token),
            outbound,
            CancellationToken::new(),
        )
        .expect("resume session");
    rejoined
}

#[test]
fn a_host_can_request_and_cancel_a_shared_download() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut guest_frames) = connect(&mut session, WireRole::Guest);
    let (host, mut host_frames) = connect(&mut session, WireRole::Host);
    command(&mut session, host, 1, download_intent());
    let job = worker.try_recv().expect("host can request a download");
    command(&mut session, guest, 1, download_intent());
    command(
        &mut session,
        host,
        2,
        Intent::CancelDownload {
            job_id: job.id.get(),
        },
    );
    assert!(job.cancel.is_cancelled(), "host signals the owned worker");
    assert!(
        !has_status(&mut guest_frames, WireDownloadStatus::Cancelled),
        "wait for staging cleanup"
    );
    assert!(
        !has_status(&mut host_frames, WireDownloadStatus::Cancelled),
        "host also waits for cleanup"
    );
    session.download_finished(job.id, JobStatus::Cancelled);
    assert!(
        has_status(&mut guest_frames, WireDownloadStatus::Cancelled),
        "guest receives cancellation"
    );
    assert!(
        has_status(&mut host_frames, WireDownloadStatus::Cancelled),
        "host receives cancellation"
    );
}

fn has_status(frames: &mut mpsc::Receiver<ServerMessage>, expected: WireDownloadStatus) -> bool {
    std::iter::from_fn(|| frames.try_recv().ok()).any(
        |frame| matches!(frame, ServerMessage::DownloadStatus { status, .. } if status == expected),
    )
}

#[test]
fn timed_out_download_details_are_private_and_restore_the_exact_copy_on_reconnect() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (requester, mut frames) = connect(&mut session, WireRole::Guest);
    let token = session
        .tokens
        .keys()
        .copied()
        .next()
        .expect("requester token");
    let (_, mut other_frames) = connect(&mut session, WireRole::Guest);
    let (_, mut host_frames) = connect(&mut session, WireRole::Host);
    let quality = karaoke_protocol::WireDownloadQuality::UpTo360p;
    command(
        &mut session,
        requester,
        1,
        Intent::RequestDownloadWithOptions {
            url: "https://youtu.be/abcdefghij0".to_owned(),
            quality,
            captions: true,
        },
    );
    let job = worker.try_recv().expect("download dispatched");
    session.download_finished(job.id, JobStatus::TimedOut);
    let expected = ServerMessage::DownloadDetails {
        protocol_version: karaoke_protocol::VERSION,
        copy: karaoke_protocol::WireDownloadCopy {
            job_id: job.id.get(),
            video_id: "abcdefghij0".to_owned(),
            quality,
            captions: true,
        },
    };
    session.disconnect(requester);
    let (outbound, mut rejoined) = mpsc::channel(OUTBOUND_CAPACITY);
    session
        .join(
            WireRole::Guest,
            Some(token),
            outbound,
            CancellationToken::new(),
        )
        .expect("resume requester session");
    for received in [&mut frames, &mut rejoined] {
        assert!(has_status(received, WireDownloadStatus::TimedOut));
        assert!(std::iter::from_fn(|| received.try_recv().ok()).any(|frame| frame == expected));
    }
    for observer in [&mut other_frames, &mut host_frames] {
        assert!(
            !std::iter::from_fn(|| observer.try_recv().ok()).any(|frame| matches!(
                frame,
                ServerMessage::DownloadDetails { .. } | ServerMessage::DownloadStatus { .. }
            ))
        );
    }
}

#[test]
fn a_full_download_queue_reports_a_distinct_rejection() {
    let mut session = Session::new(BTreeSet::new());
    let (work, _worker) = mpsc::channel(1);
    session.downloads.configure(work);
    for number in 0_u8..8 {
        let (singer, mut frames) = connect(&mut session, WireRole::Guest);
        command(
            &mut session,
            singer,
            1,
            Intent::RequestDownload {
                url: format!("https://youtu.be/abcdefghij{number}"),
            },
        );
        assert!(
            std::iter::from_fn(|| frames.try_recv().ok())
                .any(|frame| matches!(frame, ServerMessage::Accepted { .. }))
        );
    }
    let (singer, mut frames) = connect(&mut session, WireRole::Guest);
    command(
        &mut session,
        singer,
        1,
        Intent::RequestDownload {
            url: "https://youtu.be/abcdefghij8".to_owned(),
        },
    );
    assert!(has_rejection(&mut frames, WireRejection::DownloadQueueFull));
}
