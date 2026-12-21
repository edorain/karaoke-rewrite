use std::{fmt::Write as _, net::IpAddr, sync::Arc};

use axum::{
    Router,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use qrcode::{
    QrCode,
    render::{svg, unicode::Dense1x2},
    types::QrError,
};

const PAGE: &str = include_str!("../../assets/tv.html");
const SCRIPT: &str = include_str!("../../assets/tv.mjs");

#[derive(Clone)]
pub(super) struct Display {
    page: String,
    join: Option<Arc<Join>>,
}

struct Join {
    url: String,
    code: QrCode,
    svg: String,
}

impl Display {
    pub(super) fn new(join_url: &str) -> Result<Self, QrError> {
        let text = join_url
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;");
        if join_url
            .split('#')
            .next()
            .unwrap_or_default()
            .parse::<Uri>()
            .ok()
            .as_ref()
            .and_then(Uri::host)
            .is_some_and(local_only)
        {
            return Ok(Self {
                page: PAGE.replace(
                    "{{join}}",
                    &format!(r#"<p>Set KARAOKE_GUEST_BIND to your LAN address to let phones join.</p><p><a id="join-link" href="{text}">Join on this computer</a></p>"#),
                ),
                join: None,
            });
        }
        let url = join_url.to_owned();
        let code = QrCode::new(&url)?;
        let svg = code
            .render::<svg::Color<'_>>()
            .min_dimensions(256, 256)
            .build();
        let join = format!(
            r#"<a id="join-link" href="{text}" title="Open or copy the join link"><img src="/tv/join.svg" alt="Scan to join karaoke"></a><p>Scan the QR code to join</p>"#
        );
        Ok(Self {
            page: PAGE.replace("{{join}}", &join),
            join: Some(Arc::new(Join { url, code, svg })),
        })
    }

    pub(super) fn startup_banner(&self, host_origin: &str) -> Option<String> {
        let join = self.join.as_ref()?;
        let mut banner = format!(
            "Guest join URL: {}\nTV display: {host_origin}/tv\n",
            join.url
        );
        let qr = join.code.render::<Dense1x2>().build();
        for line in qr.lines() {
            // Keep the symbol dark on a light background on either terminal theme.
            banner.push_str("\x1b[30;47m");
            banner.push_str(line);
            banner.push_str("\x1b[0m\n");
        }
        Some(banner)
    }

    pub(super) fn overlay(&self) -> Option<String> {
        self.join.as_ref().and_then(|join| overlay(&join.code))
    }

    pub(super) fn idle_overlay(&self) -> Option<String> {
        let join = self.join.as_ref()?;
        let size = qr_size(&join.code, 400);
        let left = 1280_usize.saturating_sub(size) / 2;
        let top = 720_usize.saturating_sub(size) / 2;
        let qr = draw_qr(&join.code, size, left, top)?;
        Some(format!(
            "{{\\an5\\pos(640,100)\\fs52\\bord0\\shad0}}Add a song to get started\n{qr}\n{{\\an5\\pos(640,610)\\fs36\\bord0\\shad0}}Scan the QR code to join"
        ))
    }

    pub(super) fn router(self) -> Router {
        Router::new()
            .route(
                "/tv",
                get(|State(display): State<Self>| async move { display.page() }),
            )
            .route(
                "/tv/join.svg",
                get(|State(display): State<Self>| async move { display.qr() }),
            )
            .route(
                "/assets/tv.mjs",
                get(|| async {
                    super::phone::asset("text/javascript; charset=utf-8", SCRIPT.into())
                }),
            )
            .with_state(self)
    }

    pub(super) fn page(&self) -> Response {
        response("text/html; charset=utf-8", self.page.clone())
    }

    pub(super) fn qr(&self) -> Response {
        self.join.as_ref().map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |join| response("image/svg+xml", join.svg.clone()),
        )
    }
}

fn overlay(code: &QrCode) -> Option<String> {
    let size = qr_size(code, 180);
    let left = 1280_usize.saturating_sub(size).saturating_sub(24);
    draw_qr(code, size, left, 24)
}

fn qr_size(code: &QrCode, target: usize) -> usize {
    // Four white modules on every edge are required for a scannable symbol.
    let modules = code.width().saturating_add(8);
    let scale = target.checked_div(modules).unwrap_or(1).max(1);
    modules.saturating_mul(scale)
}

fn draw_qr(code: &QrCode, size: usize, left: usize, top: usize) -> Option<String> {
    let width = code.width();
    let scale = size.checked_div(width.saturating_add(8))?;
    let mut drawing = format!(
        "{{\\an7\\pos({left},{top})\\p1\\bord0\\shad0\\1c&HFFFFFF&}}m 0 0 l {size} 0 {size} {size} 0 {size}\n{{\\an7\\pos({left},{top})\\p1\\bord0\\shad0\\1c&H000000&}}"
    );
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                let x = x.saturating_add(4).saturating_mul(scale);
                let y = y.saturating_add(4).saturating_mul(scale);
                let right = x.saturating_add(scale);
                let bottom = y.saturating_add(scale);
                write!(
                    drawing,
                    "m {x} {y} l {right} {y} {right} {bottom} {x} {bottom} "
                )
                .ok()?;
            }
        }
    }
    Some(drawing)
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
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        body,
    )
        .into_response()
}
