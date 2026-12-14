use std::collections::BTreeSet;

use karaoke_jobs::{DownloadQuality, JobStatus};
use karaoke_protocol::{ClientMessage, Intent, ServerMessage, WireRole, decode_client};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::super::{ConnectionId, OUTBOUND_CAPACITY, ReceiptRequest, Session};

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, frames) = mpsc::channel(OUTBOUND_CAPACITY);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .unwrap();
    (id, frames)
}

fn intent(quality: &str, captions: &str) -> String {
    format!(
        r#"{{"type":"command","protocol_version":1,"command_id":1,"command":{{"type":"request_download_with_options","url":"https://youtu.be/abcdefghij0","quality":"{quality}","captions":{captions}}}}}"#
    )
}

fn download(quality: &str, captions: bool) -> Intent {
    let ClientMessage::Command { command, .. } =
        decode_client(&intent(quality, &captions.to_string())).unwrap()
    else {
        panic!("expected a download command");
    };
    command
}

#[test]
fn different_download_settings_dispatch_separately_and_identical_settings_share_a_job() {
    let mut session = Session::new(BTreeSet::new());
    let (send, mut worker) = mpsc::channel(1);
    session.downloads.configure(send);
    let (first, _first_frames) = join(&mut session, WireRole::Guest);
    let (second, _second_frames) = join(&mut session, WireRole::Guest);
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    for (connection, cmd) in [
        (first, download("up_to_360p", true)),
        (second, download("up_to_360p", true)),
        (host, download("up_to_720p", false)),
    ] {
        session.command(
            connection,
            ReceiptRequest {
                command_id: 1,
                expected_revision: None,
                command: cmd,
            },
        );
    }
    let first_job = worker.try_recv().unwrap();
    assert_eq!(first_job.request.options.quality, DownloadQuality::UpTo360p);
    assert!(first_job.request.options.captions);
    assert!(
        worker.try_recv().is_err(),
        "the worker starts one job at a time"
    );
    let host_queue_count = std::iter::from_fn(|| host_frames.try_recv().ok())
        .filter_map(|frame| {
            if let ServerMessage::DownloadQueueWithOptions { jobs, .. } = frame {
                Some(jobs.len())
            } else {
                None
            }
        })
        .last();
    assert_eq!(
        host_queue_count,
        Some(2),
        "the host sees two distinct copies"
    );
    session.download_finished(first_job.id, JobStatus::Failed);
    let second_job = worker.try_recv().unwrap();
    assert_ne!(first_job.id, second_job.id);
    assert_eq!(first_job.request.video, second_job.request.video);
    assert_eq!(
        second_job.request.options.quality,
        DownloadQuality::UpTo720p
    );
    assert!(!second_job.request.options.captions);
    session.download_finished(second_job.id, JobStatus::Failed);
    assert!(
        worker.try_recv().is_err(),
        "identical settings did not create a third job"
    );
}
