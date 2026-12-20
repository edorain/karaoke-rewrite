use std::collections::BTreeSet;

use karaoke_core::SongId;
use karaoke_jobs::JobStatus;
use karaoke_protocol::{
    ClientMessage, Intent, PublicState, ServerMessage, WireDownloadStatus, WireRole, decode_client,
};
use tokio::sync::mpsc;

use super::{Session, command, connect, has_status, reconnect, start_playback};

fn queue_intent() -> Intent {
    let json = r#"{"type":"command","protocol_version":1,"command_id":2,"command":{"type":"request_download_and_queue","url":"https://youtu.be/abcdefghij0","quality":"best","captions":false}}"#;
    let ClientMessage::Command { command, .. } = decode_client(json).expect("decode queue intent")
    else {
        panic!("expected a command");
    };
    command
}

fn song(path: &str) -> SongId {
    SongId::new(path.to_owned()).expect("fixture song")
}

#[test]
fn download_and_queue_replaces_video_label_with_clean_title() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, _frames) = connect(&mut session, WireRole::Guest);
    command(&mut session, guest, 1, queue_intent());
    let job = worker.try_recv().unwrap();
    let entry = session.state.pending().first().unwrap().id;
    let installed = song("Chanson [Live] [abcdefghij0].mp4");
    session.download_installed(job.id, installed.clone());
    let current = session.state.current().unwrap();
    assert_eq!(current.entry.id, entry);
    assert_eq!(current.entry.song, installed);
    assert_eq!(current.entry.title, "Chanson [Live]");
}

#[test]
fn shared_download_entries_keep_order_and_identity_through_installation() {
    let mut session = Session::new(BTreeSet::from([song("song.mp4"), song("later.mp4")]));
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut guest_frames) = connect(&mut session, WireRole::Guest);
    let (host, _host_frames) = connect(&mut session, WireRole::Host);
    start_playback(&mut session, guest);
    for client in [guest, host, guest] {
        command(&mut session, client, 2, queue_intent());
    }
    let job = worker.try_recv().expect("job dispatched");
    assert!(worker.try_recv().is_err(), "one shared job");
    let state = PublicState::from(&session.state);
    let [first, second] = state.pending.as_slice() else {
        panic!("one queue entry per requester");
    };
    assert_ne!(first.singer_id, second.singer_id);
    assert!(first.downloading && second.downloading);
    assert!(saw_entry(&mut guest_frames, first));
    command(
        &mut session,
        guest,
        3,
        Intent::AddToQueue {
            song_id: "later.mp4".to_owned(),
        },
    );
    command(&mut session, guest, 4, Intent::Skip);
    assert_eq!(
        session.state.current().unwrap().entry.song,
        song("later.mp4")
    );
    command(
        &mut session,
        guest,
        5,
        Intent::RemoveOwnEntry {
            entry: first.entry_id,
        },
    );
    session.download_installed(job.id, song("installed.mp4"));
    assert_eq!(
        session.state.current().unwrap().entry.song,
        song("later.mp4")
    );
    let state = PublicState::from(&session.state);
    let [ready] = state.pending.as_slice() else {
        panic!("removed request must stay removed");
    };
    assert_eq!(ready.entry_id, second.entry_id);
    assert_eq!(ready.song_id, "installed.mp4");
    assert!(!ready.downloading);
    command(&mut session, guest, 6, Intent::Skip);
    assert_eq!(
        session.state.current().unwrap().entry.id.get(),
        second.entry_id
    );
}

fn saw_entry(
    frames: &mut mpsc::Receiver<ServerMessage>,
    expected: &karaoke_protocol::EntryView,
) -> bool {
    std::iter::from_fn(|| frames.try_recv().ok()).any(|frame| {
        matches!(frame, ServerMessage::Event { events, .. }
            if events.iter().any(|event| matches!(event,
                karaoke_protocol::WireEvent::EntryAdded { entry } if entry == expected)))
    })
}

#[test]
fn idle_download_entries_start_on_success_and_disappear_on_failure() {
    for status in [
        JobStatus::Failed,
        JobStatus::TimedOut,
        JobStatus::Cancelled,
        JobStatus::Succeeded,
    ] {
        let mut session = Session::new(BTreeSet::new());
        let (work, mut worker) = mpsc::channel(1);
        session.downloads.configure(work);
        let (guest, _frames) = connect(&mut session, WireRole::Guest);
        command(&mut session, guest, 1, queue_intent());
        let job = worker.try_recv().unwrap();
        assert!(session.state.current().is_none());
        let entry = session.state.pending().first().unwrap().id;
        if status == JobStatus::Succeeded {
            let mut rejoined = reconnect(&mut session, guest);
            assert!(
                std::iter::from_fn(|| rejoined.try_recv().ok()).any(|frame| {
                    matches!(frame, ServerMessage::Snapshot { state, .. } if state.pending.iter()
                    .any(|pending| pending.entry_id == entry.get() && pending.downloading))
                })
            );
            session.download_installed(job.id, song("installed.mp4"));
            assert_eq!(session.state.current().unwrap().entry.id, entry);
        } else {
            session.download_finished(job.id, status);
            assert!(session.state.current().is_none());
            command(&mut session, guest, 2, queue_intent());
            let retry = worker.try_recv().expect("retry dispatched");
            assert_ne!(retry.id, job.id);
            assert_ne!(session.state.pending().first().unwrap().id, entry);
            session.download_finished(retry.id, JobStatus::Failed);
        }
        assert_eq!(session.state.pending(), []);
    }
}

#[test]
fn cancelling_a_waiting_job_and_clearing_the_queue_do_not_restore_removed_entries() {
    let mut session = Session::new(BTreeSet::new());
    let (work, mut worker) = mpsc::channel(1);
    session.downloads.configure(work);
    let (guest, mut guest_frames) = connect(&mut session, WireRole::Guest);
    let (host, mut host_frames) = connect(&mut session, WireRole::Host);
    command(&mut session, host, 1, queue_intent());
    let running = worker.try_recv().expect("host job");
    let Intent::RequestDownloadAndQueue {
        quality, captions, ..
    } = queue_intent()
    else {
        panic!("expected download and queue");
    };
    command(
        &mut session,
        guest,
        1,
        Intent::RequestDownloadAndQueue {
            url: "https://youtu.be/abcdefghij1".to_owned(),
            quality,
            captions,
        },
    );
    let waiting = std::iter::from_fn(|| host_frames.try_recv().ok())
        .find_map(|frame| {
            let ServerMessage::DownloadQueue { jobs, .. } = frame else {
                return None;
            };
            jobs.into_iter()
                .find(|job| job.video_id == "abcdefghij1")
                .map(|job| job.job_id)
        })
        .expect("pending job on host listener");
    assert_eq!(session.state.pending().len(), 2);
    command(
        &mut session,
        host,
        2,
        Intent::CancelDownload { job_id: waiting },
    );
    assert!(has_status(&mut guest_frames, WireDownloadStatus::Cancelled));
    assert_eq!(session.state.pending().len(), 1);
    assert!(!running.cancel.is_cancelled());
    command(&mut session, host, 3, Intent::ClearQueue);
    assert_eq!(session.state.pending(), []);
    let installed = song("installed.mp4");
    session.download_installed(running.id, installed.clone());
    assert!(session.state.has_song(&installed));
    assert_eq!(session.state.pending(), []);
    assert!(session.state.current().is_none());
}
