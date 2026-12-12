use std::net::IpAddr;

use axum::{
    Router,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use qrcode::{QrCode, render::svg, types::QrError};

const PAGE: &str = include_str!("../../assets/tv.html");
const SCRIPT: &str = include_str!("../../assets/tv.mjs");

#[derive(Clone)]
pub(super) struct Display {
    page: String,
    qr: Option<String>,
}

impl Display {
    pub(super) fn new(guest_origin: &str) -> Result<Self, QrError> {
        if guest_origin
            .parse::<Uri>()
            .ok()
            .as_ref()
            .and_then(Uri::host)
            .is_some_and(local_only)
        {
            return Ok(Self {
                page: PAGE.replace(
                    "{{join}}",
                    "<p>Set KARAOKE_GUEST_BIND to your LAN address to let phones join.</p>",
                ),
                qr: None,
            });
        }
        let url = format!("{guest_origin}/");
        let qr = QrCode::new(&url)?
            .render::<svg::Color<'_>>()
            .min_dimensions(256, 256)
            .build();
        let text = url
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let join = format!(r#"<img src="/tv/join.svg" alt="Scan to join karaoke"><p>{text}</p>"#);
        Ok(Self {
            page: PAGE.replace("{{join}}", &join),
            qr: Some(qr),
        })
    }

    pub(super) fn page(&self) -> Response {
        response("text/html; charset=utf-8", self.page.clone())
    }

    pub(super) fn qr(&self) -> Response {
        self.qr.as_ref().map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |qr| response("image/svg+xml", qr.clone()),
        )
    }
}

pub(super) fn router(display: Display) -> Router {
    Router::new()
        .route(
            "/tv",
            get(|State(display): State<Display>| async move { display.page() }),
        )
        .route(
            "/tv/join.svg",
            get(|State(display): State<Display>| async move { display.qr() }),
        )
        .route(
            "/assets/tv.mjs",
            get(|| async { super::phone::asset("text/javascript; charset=utf-8", SCRIPT.into()) }),
        )
        .with_state(display)
}

fn local_only(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

fn response(content_type: &'static str, body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}
