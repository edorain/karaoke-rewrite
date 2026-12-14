use std::{fs, os::unix::fs::PermissionsExt};

use super::{DownloadWork, Downloader, JobStatus, Transfer, YtDlp};
use crate::{JobId, VideoId};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn a_failed_subprocess_cleans_its_partial_download() {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let root = fixture.path().join("library");
    fs::create_dir(&root).expect("create library");
    let existing = root.join("existing.mp4");
    fs::write(&existing, b"existing file").expect("create existing file");
    let binary = fixture.path().join("fake-yt-dlp");
    fs::write(
        &binary,
        r#"#!/bin/sh
while [ "$#" -gt 0 ]; do
    if [ "$1" = --output ]; then
        printf partial > "$2"
        exit 1
    fi
    shift
done
exit 2
"#,
    )
    .expect("write executable fixture");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).expect("make fixture runnable");
    let runtime = Handle::current();
    let adapter = YtDlp {
        root: root.clone(),
        binary: binary.to_str().expect("UTF-8 fixture path").to_owned(),
    };
    let result = tokio::task::spawn_blocking(move || {
        let work = DownloadWork {
            id: JobId::new(1),
            video: VideoId::from_url("https://youtu.be/abcdefghij0").expect("valid fixture"),
            cancel: CancellationToken::new(),
        };
        let shutdown = CancellationToken::new();
        let transfer = Transfer::new(&work, &shutdown, &runtime).expect("valid deadline");
        adapter.download(&transfer)
    })
    .await
    .expect("worker joins");
    assert_eq!(
        result,
        Err(JobStatus::Failed),
        "real process exit is mapped to failure"
    );
    let paths: Vec<_> = fs::read_dir(&root)
        .expect("read library")
        .map(|entry| entry.expect("library entry").path())
        .collect();
    assert_eq!(
        paths,
        vec![existing],
        "partial download and staging directory were removed"
    );
}
