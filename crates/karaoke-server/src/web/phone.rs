use axum::{
    body::Body,
    http::header,
    response::{IntoResponse, Response},
};

const PAGE: &str = include_str!("../../assets/phone.html");
const STYLESHEET: &str = include_str!("../../assets/karaoke.css");
const PHONE: &str = include_str!("../../assets/phone.mjs");
const SESSION: &str = include_str!("../../assets/session.mjs");
const PREVIEW: &str = include_str!("../../assets/phone-preview.html");
const PREVIEW_STYLESHEET: &str = include_str!("../../assets/phone-preview.css");
const PREVIEW_SCRIPT: &str = include_str!("../../assets/phone-preview.mjs");
const LIBRARY_HERO: &[u8] = include_bytes!("../../assets/library-hero.webp");

pub(super) fn page() -> Response {
    asset("text/html; charset=utf-8", PAGE.into())
}

pub(super) fn host_page() -> Response {
    let page = PAGE.replace(
        "<!-- host navigation -->",
        r#"<a class="tv-link" href="/tv" target="_blank" rel="noopener">Open TV display</a>"#,
    );
    asset("text/html; charset=utf-8", page.into())
}

pub(super) fn stylesheet() -> Response {
    asset("text/css; charset=utf-8", STYLESHEET.into())
}

pub(super) fn script() -> Response {
    asset("text/javascript; charset=utf-8", PHONE.into())
}

pub(super) fn session_script() -> Response {
    asset("text/javascript; charset=utf-8", SESSION.into())
}

pub(super) fn preview() -> Response {
    asset("text/html; charset=utf-8", PREVIEW.into())
}

pub(super) fn preview_stylesheet() -> Response {
    asset("text/css; charset=utf-8", PREVIEW_STYLESHEET.into())
}

pub(super) fn preview_script() -> Response {
    asset("text/javascript; charset=utf-8", PREVIEW_SCRIPT.into())
}

pub(super) fn library_hero() -> Response {
    asset("image/webp", LIBRARY_HERO.into())
}

pub(super) fn asset(content_type: &'static str, body: Body) -> Response {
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
