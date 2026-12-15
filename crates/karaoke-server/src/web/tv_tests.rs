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

#[tokio::test]
async fn startup_banner_shows_the_tv_url_and_the_same_qr_as_the_tv_page() {
    let display = Display::new("http://192.0.2.2:9876").expect("encode join URL");
    let banner = display
        .startup_banner("http://127.0.0.1:9888")
        .expect("LAN startup display");
    let mut lines = banner.lines();
    assert_eq!(lines.next(), Some("Guest join URL: http://192.0.2.2:9876/"));
    assert_eq!(lines.next(), Some("TV display: http://127.0.0.1:9888/tv"));

    let code = qrcode::QrCode::new("http://192.0.2.2:9876/").expect("valid join URL");
    let qr = code.render::<qrcode::render::unicode::Dense1x2>().build();
    assert!(lines.eq(qr.lines().map(|line| format!("\x1b[30;47m{line}\x1b[0m"))));
    let tv = body(display.qr()).await;
    assert_eq!(
        tv,
        code.render::<qrcode::render::svg::Color<'_>>()
            .min_dimensions(256, 256)
            .build(),
    );
}

#[test]
fn startup_banner_suppresses_qr_for_local_only_guest_origins() {
    for origin in [
        "http://localhost:8787",
        "http://[::1]:8787",
        "http://0.0.0.0:8787",
    ] {
        let display = Display::new(origin).expect("local setup display");
        assert!(display.startup_banner("http://127.0.0.1:8788").is_none());
    }
}
