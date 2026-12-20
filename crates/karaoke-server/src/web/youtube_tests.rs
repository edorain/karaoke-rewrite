use std::{collections::BTreeSet, fs, os::unix::fs::PermissionsExt, sync::Arc};

use axum::{
    body::to_bytes,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
};
use karaoke_jobs::YtDlp;
use karaoke_protocol::YouTubeQuery;
use tokio::{
    sync::{Semaphore, mpsc, oneshot},
    task::JoinSet,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{actor::Message, config::Endpoint};

use super::{
    Listener,
    youtube::{SearchListener, search},
};

struct Fixture {
    _dir: tempfile::TempDir,
    state: SearchListener,
    headers: HeaderMap,
    workers: JoinSet<()>,
    actor_shutdown: CancellationToken,
}

async fn provider() -> (tempfile::TempDir, YtDlp) {
    let fixture = tempfile::tempdir().expect("temporary fixture");
    let binary = fixture.path().join("fake-yt-dlp");
    fs::write(
        &binary,
        r#"#!/bin/sh
if [ "$2" = --version ]; then
    echo 2026.12.06
    exit 0
fi
[ "$2" = --flat-playlist ] && [ "$3" = --simulate ] || exit 1
for arg do
    last=$arg
done
[ "$last" = 'ytsearch10:Étoile karaoke' ] || exit 1
printf 'abcdefghij0\tÉtoile "live"\nbad-id\tDiscard this\nabcdefghij1\tSecond result\n'
"#,
    )
    .expect("write executable");
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).expect("make executable");
    let downloader = YtDlp::check(
        fixture.path().into(),
        binary.to_str().expect("UTF-8 fixture path").to_owned(),
    )
    .await
    .expect("pinned tool");
    (fixture, downloader)
}

async fn fixture() -> Fixture {
    let (fixture, downloader) = provider().await;
    let (actor, mailbox) = mpsc::channel(8);
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
    let mut workers = JoinSet::new();
    workers.spawn(async move { crate::actor::run(mailbox, stop, BTreeSet::new()).await });
    let authorization = super::tests::admitted_header(&actor).await;
    let listener = Listener {
        endpoint: Endpoint {
            bind: "127.0.0.1:8787".parse().expect("valid address"),
            authority: "127.0.0.1:8787".to_owned(),
            origin: "http://127.0.0.1:8787".to_owned(),
        },
        role: karaoke_protocol::WireRole::Guest,
        invitation: crate::web::TEST_INVITATION,
        actor,
        shutdown: CancellationToken::new(),
        connections: TaskTracker::new(),
        debug_state: false,
    };
    let state = SearchListener {
        listener,
        downloader: Arc::new(downloader),
        permits: Arc::new(Semaphore::new(1)),
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://127.0.0.1:8787"),
    );
    headers.insert(header::AUTHORIZATION, authorization);
    Fixture {
        _dir: fixture,
        state,
        headers,
        workers,
        actor_shutdown: shutdown,
    }
}

impl Fixture {
    async fn diagnostics(&self) -> karaoke_protocol::Diagnostics {
        let (reply, response) = oneshot::channel();
        self.state
            .listener
            .actor
            .send(Message::Inspect(reply))
            .await
            .unwrap();
        response.await.unwrap()
    }

    async fn stop(self) {
        self.actor_shutdown.cancel();
        self.workers.join_all().await;
    }

    async fn request(&self, q: &str) -> Response {
        search(
            State(self.state.clone()),
            ConnectInfo("127.0.0.1:44000".parse().expect("valid peer")),
            self.headers.clone(),
            Query(YouTubeQuery { q: q.to_owned() }),
        )
        .await
    }
}

#[tokio::test]
async fn youtube_search_returns_canonical_videos_without_changing_actor_state() {
    let fixture = fixture().await;
    let before = fixture.diagnostics().await;
    let response = fixture.request("  Étoile karaoke  ").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), 4096)
        .await
        .expect("search body");
    assert_eq!(
        std::str::from_utf8(&body).expect("UTF-8 search results"),
        r#"[{"title":"Étoile \"live\"","url":"https://www.youtube.com/watch?v=abcdefghij0"},{"title":"Second result","url":"https://www.youtube.com/watch?v=abcdefghij1"}]"#
    );
    assert_eq!(
        fixture.diagnostics().await,
        before,
        "search leaves state unchanged"
    );
    fixture.stop().await;
}

#[tokio::test]
async fn youtube_search_rejects_invalid_busy_or_unauthorized_requests() {
    let mut fixture = fixture().await;
    assert_eq!(
        fixture.request("wrong query").await.status(),
        StatusCode::BAD_GATEWAY
    );
    for invalid in [String::new(), "a\nb".to_owned(), "é".repeat(129)] {
        assert_eq!(
            fixture.request(&invalid).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    let permit = fixture
        .state
        .permits
        .try_acquire()
        .expect("occupy provider");
    assert_eq!(
        fixture.request("Étoile karaoke").await.status(),
        StatusCode::TOO_MANY_REQUESTS
    );
    drop(permit);
    fixture.state.listener.shutdown.cancel();
    assert_eq!(
        fixture.request("Étoile karaoke").await.status(),
        StatusCode::SERVICE_UNAVAILABLE
    );
    fixture.headers.remove(header::AUTHORIZATION);
    assert_eq!(
        fixture.request("Étoile karaoke").await.status(),
        StatusCode::UNAUTHORIZED
    );
    fixture.headers.remove(header::ORIGIN);
    assert_eq!(
        fixture.request("Étoile karaoke").await.status(),
        StatusCode::FORBIDDEN
    );
    fixture.stop().await;
}
