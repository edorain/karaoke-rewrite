use std::{collections::BTreeSet, io};

use karaoke_core::SongId;
use karaoke_library::{ScanReport, Song};
use karaoke_protocol::{
    Intent, LibraryQuery, LibraryStatus, ServerMessage, WireRejection, WireRole,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::library_worker::Scanned;

use super::super::{ConnectionId, ReceiptRequest, Session};

fn room() -> (Session, mpsc::Receiver<()>) {
    let (requests, rx) = mpsc::channel(1);
    let mut session = Session::new(BTreeSet::new());
    session.library.configure(requests);
    (session, rx)
}

fn join(session: &mut Session, role: WireRole) -> (ConnectionId, mpsc::Receiver<ServerMessage>) {
    let (outbound, mut rx) = mpsc::channel(64);
    let id = session
        .join(role, None, outbound, CancellationToken::new())
        .expect("session join");
    rx.try_recv().expect("welcome");
    rx.try_recv().expect("initial snapshot");
    (id, rx)
}

#[test]
fn successful_scan_installs_search_index_and_failed_rescan_retains_it() {
    let (mut session, _requests) = room();
    let (client, mut frames) = join(&mut session, WireRole::Guest);
    let id = SongId::new("Album/Étoile.mp4".to_owned()).expect("valid song ID");

    session.library_scanned(Ok(Scanned::from(ScanReport {
        songs: vec![Song {
            id: id.clone(),
            title: "Étoile".to_owned(),
        }],
        warnings: Vec::new(),
    })));
    assert!(
        matches!(
            frames.try_recv().expect("catalog publication"),
            ServerMessage::Event { .. }
        ),
        "a successful scan publishes a revision"
    );
    let search = LibraryQuery {
        q: Some("e\u{301}TOI".to_owned()),
        ..LibraryQuery::default()
    };
    let first = session.library_page(&search);
    assert_eq!(first.status, LibraryStatus::Ready, "the scanner is ready");
    assert_eq!(
        first.songs.first().map(|song| song.song_id.as_str()),
        Some(id.as_str()),
        "the installed catalog is searchable"
    );
    queue_catalogued_song(&mut session, client, &id, &mut frames);

    session.library_scanned(Err(io::Error::from(io::ErrorKind::NotFound)));
    let failed = session.library_page(&search);
    assert_eq!(
        failed.status,
        LibraryStatus::Failed,
        "a failed root scan is visible"
    );
    assert_eq!(
        failed.songs, first.songs,
        "a failed root scan preserves the previous catalog"
    );
    assert_eq!(
        failed.catalog_revision, first.catalog_revision,
        "a failed scan publishes no replacement"
    );
}

fn queue_catalogued_song(
    session: &mut Session,
    client: ConnectionId,
    id: &SongId,
    frames: &mut mpsc::Receiver<ServerMessage>,
) {
    session.command(
        client,
        ReceiptRequest {
            command_id: 1,
            expected_revision: None,
            command: Intent::AddToQueue {
                song_id: id.as_str().to_owned(),
            },
        },
    );
    assert!(
        matches!(
            frames.try_recv().expect("queue event"),
            ServerMessage::Event { .. }
        ),
        "the loaded catalog drives queue acceptance"
    );
    assert!(
        matches!(
            frames.try_recv().expect("queue receipt"),
            ServerMessage::Accepted { .. }
        ),
        "the catalogued song is accepted"
    );
}

#[test]
fn only_a_host_can_enqueue_a_rescan_and_receipt_retries_do_not_repeat_it() {
    let (mut session, mut requests) = room();
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    host_frames.try_recv().expect("guest joined");
    let request = ReceiptRequest {
        command_id: 1,
        expected_revision: None,
        command: Intent::RescanLibrary,
    };
    session.command(guest, request.clone());
    assert!(
        matches!(
            guest_frames.try_recv().expect("rejection"),
            ServerMessage::Rejected {
                reason: WireRejection::Forbidden,
                ..
            }
        ),
        "guest cannot rescan"
    );
    assert!(requests.try_recv().is_err(), "no worker message went out");
    session.command(host, request.clone());
    let accepted = host_frames.try_recv().expect("accepted receipt");
    assert!(
        matches!(accepted, ServerMessage::Accepted { .. }),
        "host may schedule a scan"
    );
    requests.try_recv().expect("one worker request");
    session.command(host, request);
    assert_eq!(
        host_frames.try_recv().expect("cached receipt"),
        accepted,
        "retry returns the same outcome"
    );
    assert!(requests.try_recv().is_err(), "the command is not repeated");
}
