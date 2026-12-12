use axum::{body::to_bytes, http::header, response::Response};

use super::tv::Display;

async fn body(response: Response) -> String {
    let bytes = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("bounded response");
    String::from_utf8(bytes.to_vec()).expect("UTF-8 response")
}

#[tokio::test]
async fn host_controls_link_to_the_tv_display() {
    let host = body(super::phone::host_page()).await;
    let guest = body(super::phone::page()).await;
    assert!(
        host.contains(r#"href="/tv""#),
        "host navigation opens the TV view"
    );
    assert!(
        host.contains("Open TV display"),
        "the link describes its destination"
    );
    assert!(
        !guest.contains(r#"href="/tv""#),
        "the guest page only links to available routes"
    );
}

#[tokio::test]
async fn tv_uses_the_configured_guest_url_and_bundled_qr() {
    let display = Display::new("http://karaoke.local:8787").expect("encode join URL");
    let html = body(display.page()).await;
    assert!(html.contains("http://karaoke.local:8787/"));
    assert!(html.contains(r#"src="/tv/join.svg""#));
    assert!(html.contains(r#"src="/assets/tv.mjs""#));
    assert!(html.contains("Add a song to get started"));

    let response = display.qr();
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/svg+xml");
    let svg = body(response).await;
    assert!(svg.contains("<svg"));
    assert!(svg.contains("<path"));
    assert_ne!(
        svg,
        body(Display::new("http://192.0.2.2:8787").expect("QR").qr()).await,
        "changing the join URL changes the QR"
    );
}

#[tokio::test]
async fn tv_does_not_offer_a_loopback_join_url_to_phones() {
    let display = Display::new("http://127.0.0.1:8787").expect("local setup display");
    let html = body(display.page()).await;
    assert!(html.contains("KARAOKE_GUEST_BIND"));
    assert!(!html.contains(r#"src="/tv/join.svg""#));
    assert_eq!(display.qr().status(), axum::http::StatusCode::NOT_FOUND);
}
