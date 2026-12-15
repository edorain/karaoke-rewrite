use super::{
    Intent, LibraryQuery, ReceiptRequest, Scanned, ServerMessage, WireRejection, WireRole,
    assert_rejected, browse_fixture, io, join, mpsc, rename_request, room,
};

const SOURCE: &str = "Karaoke Root.mp4";

#[test]
fn delete_reserves_the_song_and_publishes_before_receipt() {
    let (mut session, _scans) = room();
    let (worker, mut jobs) = mpsc::channel(1);
    session.configure_deletes(worker);
    session.library_scanned(Ok(Scanned::from(browse_fixture())));
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    let (guest, mut guest_frames) = join(&mut session, WireRole::Guest);
    host_frames.try_recv().expect("guest joined");

    let delete = delete_request(1, SOURCE);
    session.command(guest, delete.clone());
    assert_rejected(&mut guest_frames, WireRejection::Forbidden);
    assert!(jobs.try_recv().is_err());

    session.command(host, delete.clone());
    assert_eq!(
        jobs.try_recv().expect("one delete request").as_str(),
        SOURCE
    );
    session.command(host, delete.clone());
    assert!(jobs.try_recv().is_err());
    assert!(host_frames.try_recv().is_err());

    session.command(host, rename_request(2, SOURCE));
    assert_rejected(&mut host_frames, WireRejection::Busy);
    session.command(host, delete_request(3, "Étage/01.MP4"));
    assert_rejected(&mut host_frames, WireRejection::Busy);
    let add = add_request(4, SOURCE);
    session.command(guest, add.clone());
    assert_rejected(&mut guest_frames, WireRejection::Busy);

    session.delete_finished(Ok(()));
    assert!(matches!(
        host_frames.try_recv(),
        Ok(ServerMessage::Event { .. })
    ));
    let accepted = host_frames.try_recv().expect("receipt after publication");
    assert!(matches!(accepted, ServerMessage::Accepted { .. }));
    guest_frames.try_recv().expect("guest catalog event");
    session.command(host, delete);
    assert_eq!(host_frames.try_recv().expect("cached receipt"), accepted);
    session.command(guest, add);
    assert_rejected(&mut guest_frames, WireRejection::UnknownSong);
    let page = session.library_page(&LibraryQuery::default());
    assert!(!page.folders.iter().any(String::is_empty));
}

#[test]
fn delete_rejects_the_current_load_and_a_pending_song() {
    let (mut session, _scans) = room();
    let (worker, mut jobs) = mpsc::channel(1);
    session.configure_deletes(worker);
    session.library_scanned(Ok(Scanned::from(browse_fixture())));
    let (host, mut frames) = join(&mut session, WireRole::Host);
    for (command_id, song_id) in [(1, "Étage/01.MP4"), (2, "Étage/02.mp4")] {
        session.command(host, add_request(command_id, song_id));
        frames.try_recv().expect("queue event");
        frames.try_recv().expect("queue accepted");
        session.command(host, delete_request(command_id + 2, song_id));
        assert_rejected(&mut frames, WireRejection::SongInUse);
        assert!(jobs.try_recv().is_err());
    }
}

#[test]
fn a_failed_delete_keeps_the_catalog_and_releases_the_queue_reservation() {
    let (mut session, _scans) = room();
    let (worker, mut jobs) = mpsc::channel(1);
    session.configure_deletes(worker);
    session.library_scanned(Ok(Scanned::from(browse_fixture())));
    let (host, mut host_frames) = join(&mut session, WireRole::Host);
    session.command(host, delete_request(1, SOURCE));
    jobs.try_recv().expect("scheduled delete");
    session.delete_finished(Err(io::ErrorKind::PermissionDenied.into()));
    assert_rejected(&mut host_frames, WireRejection::LibraryDeleteFailed);
    session.command(host, add_request(2, SOURCE));
    assert!(matches!(
        host_frames.try_recv(),
        Ok(ServerMessage::Event { .. })
    ));
    assert!(matches!(
        host_frames.try_recv(),
        Ok(ServerMessage::Accepted { .. })
    ));
}

fn delete_request(command_id: u64, song_id: &str) -> ReceiptRequest {
    ReceiptRequest {
        command_id,
        expected_revision: None,
        command: Intent::DeleteSong {
            song_id: song_id.to_owned(),
        },
    }
}

fn add_request(command_id: u64, song_id: &str) -> ReceiptRequest {
    ReceiptRequest {
        command_id,
        expected_revision: None,
        command: Intent::AddToQueue {
            song_id: song_id.to_owned(),
        },
    }
}
