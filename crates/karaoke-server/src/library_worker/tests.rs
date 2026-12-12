use std::{fs, time::Duration};

use karaoke_library::FileMediaStore;
use tokio::{sync::mpsc, task::JoinSet, time::timeout};
use tokio_util::sync::CancellationToken;

use super::{Message, Scanned, run};

async fn next_scan(receiver: &mut mpsc::Receiver<Message>) -> Scanned {
    let message = timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("worker reports without a sleep")
        .expect("actor mailbox stays open");
    let Message::LibraryScanned(scan) = message else {
        panic!("expected a worker scan report");
    };
    scan.expect("fixture scan succeeds")
}

#[tokio::test]
async fn worker_scans_at_startup_and_on_request_then_shuts_down() {
    let root = tempfile::tempdir().expect("temporary library");
    let first = root.path().join("first.mp4");
    fs::write(&first, b"fixture").expect("write first source");
    let root_path = root.path().to_str().expect("UTF-8 fixture root");
    let store = FileMediaStore::new(root_path.into());
    let shutdown = CancellationToken::new();
    let worker_stop = shutdown.clone();
    let (requests, scans) = mpsc::channel(1);
    let (actor, mut mailbox) = mpsc::channel(2);
    let mut tasks = JoinSet::new();
    tasks.spawn_blocking(move || run(&store, scans, &actor, &worker_stop));

    let initial = next_scan(&mut mailbox).await;
    assert_eq!(
        initial
            .catalog
            .search("")
            .next()
            .map(|song| song.title.as_str()),
        Some("first"),
        "the startup scan reaches the actor mailbox"
    );
    fs::remove_file(&first).expect("remove the first source");
    fs::write(root.path().join("replacement.MP4"), b"fixture").expect("write replacement");
    requests.send(()).await.expect("queue a rescan");
    let updated = next_scan(&mut mailbox).await;
    assert_eq!(
        updated
            .catalog
            .search("")
            .next()
            .map(|song| song.title.as_str()),
        Some("replacement"),
        "a rescan publishes a replacement rather than adding to the old scan"
    );

    shutdown.cancel();
    drop(requests);
    assert!(
        timeout(Duration::from_secs(2), tasks.join_all())
            .await
            .is_ok(),
        "the blocking worker joins on shutdown"
    );
}
