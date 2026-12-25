use std::time::Duration;

use axum::http::{HeaderMap, HeaderValue, header};
use karaoke_protocol::WireRole;
use tokio::{sync::mpsc, time::Instant};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::config::Endpoint;

use super::{CommandBudget, Listener, authorized};

#[tokio::test]
async fn phone_page_and_assets_are_embedded_and_same_origin() {
    use axum::body::to_bytes;

    let response = super::phone::page();
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/html; charset=utf-8",
        "root serves HTML"
    );
    let page = to_bytes(response.into_body(), 32 * 1024)
        .await
        .expect("embedded HTML");
    let html = std::str::from_utf8(&page).expect("UTF-8 HTML");
    assert!(
        html.contains(r#"href="/assets/karaoke.css""#),
        "style is bundled at the same origin"
    );
    assert!(
        html.contains(r#"src="/assets/phone.mjs""#),
        "script is bundled at the same origin"
    );
    assert!(
        !html.contains("https://"),
        "the phone page has no external asset dependency"
    );
    assert_eq!(
        super::phone::session_script().headers()[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8",
        "the wire client is a JavaScript module"
    );
}

#[test]
fn every_module_that_the_phone_script_imports_is_served() {
    let script = include_str!("../../assets/phone.mjs");
    let imported: Vec<_> = script
        .lines()
        .filter_map(|line| line.strip_prefix("import "))
        .filter_map(|line| line.split('"').nth(1))
        .filter_map(|path| path.strip_prefix("./"))
        .collect();
    for module in imported {
        let path = format!("/assets/{module}");
        let served = ["/assets/session.mjs", "/assets/localization.mjs"].contains(&path.as_str())
            || super::phone::PHONE_MODULES
                .iter()
                .any(|(served, _)| *served == path);
        assert!(served, "{path} is imported by phone.mjs but not served");
    }
}

#[test]
fn host_checks_loopback_host_and_origin_without_trusting_forwarded_headers() {
    let (actor, _mailbox) = mpsc::channel(1);
    let listener = Listener {
        endpoint: Endpoint {
            bind: "127.0.0.1:8788".parse().expect("valid address"),
            authority: "127.0.0.1:8788".to_owned(),
            origin: "http://127.0.0.1:8788".to_owned(),
        },
        role: WireRole::Host,
        invitation: crate::web::TEST_INVITATION,
        actor,
        shutdown: CancellationToken::new(),
        connections: TaskTracker::new(),
        debug_state: false,
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8788"));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://127.0.0.1:8788"),
    );
    headers.insert("x-forwarded-for", HeaderValue::from_static("127.0.0.1"));
    let peer = "127.0.0.1:40000".parse().expect("loopback peer");
    assert!(
        authorized(&listener, peer, &headers),
        "allowed host and origin can upgrade"
    );
    let remote = "192.0.2.1:40000".parse().expect("non-loopback peer");
    assert!(
        !authorized(&listener, remote, &headers),
        "a forwarded header cannot grant local authority"
    );
    headers.append(
        header::ORIGIN,
        HeaderValue::from_static("http://other.invalid"),
    );
    assert!(
        !authorized(&listener, peer, &headers),
        "duplicate origin headers fail closed"
    );
}

#[test]
fn command_budget_allows_a_burst_then_refills_at_twenty_per_second() {
    let initial = Instant::now();
    let mut budget = CommandBudget::new(initial);
    for _ in 0_u8..40 {
        assert!(budget.take(initial), "the initial burst is admitted");
    }
    assert!(
        !budget.take(initial),
        "a command over the burst returns busy"
    );
    let early = initial
        .checked_add(Duration::from_millis(49))
        .expect("small interval");
    assert!(!budget.take(early), "the next slot is not ready");
    let ready = initial
        .checked_add(Duration::from_millis(50))
        .expect("small interval");
    assert!(
        budget.take(ready),
        "one additional command is admitted every 50ms"
    );
    assert!(!budget.take(ready), "the credit was spent");
}

#[tokio::test]
async fn library_handler_returns_search_results_from_the_actor() {
    use std::collections::BTreeSet;

    use axum::{
        body::to_bytes,
        extract::{ConnectInfo, Query, State},
        http::StatusCode,
    };
    use karaoke_core::SongId;
    use karaoke_library::{ScanReport, Song};
    use karaoke_protocol::LibraryQuery;
    use tokio::task::JoinSet;

    use crate::{
        actor::{self, Message},
        library_worker::Scanned,
    };

    let (actor, mailbox) = mpsc::channel(3);
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
    let mut workers = JoinSet::new();
    workers.spawn(async move { actor::run(mailbox, stop, BTreeSet::new()).await });
    let listener = guest_listener(actor.clone(), shutdown.clone());
    let report = ScanReport {
        songs: vec![Song {
            id: SongId::new("Étoile.MP4".to_owned()).expect("valid song ID"),
            title: "Étoile".to_owned(),
        }],
        warnings: Vec::new(),
    };
    actor
        .send(Message::LibraryScanned(Ok(Scanned::from(report))))
        .await
        .expect("post catalog");
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    headers.insert(header::AUTHORIZATION, admitted_header(&actor).await);
    let peer = ConnectInfo("127.0.0.1:44000".parse().expect("valid peer"));
    let query = Query(LibraryQuery {
        q: Some("e\u{301}TO".to_owned()),
        ..LibraryQuery::default()
    });
    let response = super::browse_library(State(listener), peer, headers, query).await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "browse returns a JSON page"
    );
    let bytes = to_bytes(response.into_body(), 4096)
        .await
        .expect("small response");
    let json = std::str::from_utf8(&bytes).expect("UTF-8 response");
    assert!(
        json.contains(r#""song_id":"Étoile.MP4","title":"Étoile""#),
        "the page exposes the original ID and title"
    );
    shutdown.cancel();
    workers.join_all().await;
}

fn guest_listener(
    actor: mpsc::Sender<crate::actor::Message>,
    shutdown: CancellationToken,
) -> Listener {
    Listener {
        endpoint: Endpoint {
            bind: "127.0.0.1:8787".parse().expect("valid address"),
            authority: "127.0.0.1:8787".to_owned(),
            origin: "http://127.0.0.1:8787".to_owned(),
        },
        role: WireRole::Guest,
        invitation: crate::web::TEST_INVITATION,
        actor,
        shutdown,
        connections: TaskTracker::new(),
        debug_state: false,
    }
}

#[tokio::test]
async fn guest_catalog_requires_an_admitted_participant() {
    use axum::{
        extract::{ConnectInfo, Query, State},
        http::StatusCode,
    };
    use karaoke_protocol::LibraryQuery;

    let (actor, mut mailbox) = mpsc::channel(1);
    let listener = guest_listener(actor, CancellationToken::new());
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    let peer = ConnectInfo("127.0.0.1:44000".parse().unwrap());
    let response = tokio::select! {
        response = super::browse_library(State(listener), peer, headers, Query(LibraryQuery::default())) => response,
        message = mailbox.recv() => panic!("unauthenticated request reached the actor: {}", message.is_some()),
    };
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

pub(super) async fn admitted_header(actor: &mpsc::Sender<crate::actor::Message>) -> HeaderValue {
    use crate::actor::Message;
    use karaoke_protocol::ServerMessage;
    use tokio::sync::oneshot;
    let (outbound, mut incoming) = mpsc::channel(64);
    let (response, joined) = oneshot::channel();
    actor
        .send(Message::Join {
            role: WireRole::Guest,
            token: None,
            outbound,
            cancelled: CancellationToken::new(),
            response,
        })
        .await
        .unwrap();
    joined.await.unwrap().unwrap();
    let ServerMessage::Welcome {
        token: Some(token), ..
    } = incoming.recv().await.unwrap()
    else {
        panic!("actor must issue a participant token");
    };
    format!("Bearer {}", String::from(token)).parse().unwrap()
}

#[test]
fn exit_requires_local_host_with_matching_origin() {
    use axum::http::StatusCode;

    let (actor, _mailbox) = mpsc::channel(1);
    let shutdown = CancellationToken::new();
    let mut listener = guest_listener(actor, shutdown.clone());
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:8787"));
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://127.0.0.1:8787"),
    );
    let local = "127.0.0.1:40000".parse().unwrap();
    let remote = "192.0.2.1:40000".parse().unwrap();

    assert_eq!(
        super::exit_session(&listener, local, &headers),
        StatusCode::FORBIDDEN
    );
    listener.role = WireRole::Host;
    assert_eq!(
        super::exit_session(&listener, remote, &headers),
        StatusCode::FORBIDDEN
    );
    let mut wrong = headers.clone();
    wrong.insert(
        header::ORIGIN,
        HeaderValue::from_static("http://other.invalid"),
    );
    assert_eq!(
        super::exit_session(&listener, local, &wrong),
        StatusCode::FORBIDDEN
    );
    assert!(!shutdown.is_cancelled());
    assert_eq!(
        super::exit_session(&listener, local, &headers),
        StatusCode::NO_CONTENT
    );
    assert!(shutdown.is_cancelled());
}
