use axum::{
    body::Body,
    http::header,
    response::{IntoResponse, Response},
};
const HOST_PAGE: &str = include_str!("../../assets/host.html");
const HOST_STYLESHEET: &str = concat!(
    include_str!("../../assets/phone-preview.css"),
    include_str!("../../assets/host.css"),
);
const PHONE: &str = include_str!("../../assets/phone.mjs");
const SESSION: &str = include_str!("../../assets/session.mjs");
const LOCALIZATION: &str = include_str!("../../assets/localization.mjs");
const GUEST_PAGE: &str = include_str!("../../assets/phone-preview.html");
const GUEST_STYLESHEET: &str = include_str!("../../assets/phone-preview.css");
const PREVIEW_SCRIPT: &str = include_str!("../../assets/phone-preview.mjs");
const LIBRARY_HERO: &[u8] = include_bytes!("../../assets/library-hero.webp");

pub(super) fn page() -> Response {
    asset("text/html; charset=utf-8", GUEST_PAGE.into())
}

pub(super) fn host_page() -> Response {
    asset("text/html; charset=utf-8", HOST_PAGE.into())
}

pub(super) fn lan_host_page() -> Response {
    asset(
        "text/html; charset=utf-8",
        HOST_PAGE
            .replace("/assets/host.css", "/host/assets/host.css")
            .into(),
    )
}

pub(super) fn host_stylesheet() -> Response {
    asset("text/css; charset=utf-8", HOST_STYLESHEET.into())
}

pub(super) fn guest_stylesheet() -> Response {
    asset("text/css; charset=utf-8", GUEST_STYLESHEET.into())
}

pub(super) fn script() -> Response {
    asset("text/javascript; charset=utf-8", PHONE.into())
}

pub(super) fn session_script() -> Response {
    asset("text/javascript; charset=utf-8", SESSION.into())
}

pub(super) fn localization_script() -> Response {
    asset("text/javascript; charset=utf-8", LOCALIZATION.into())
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
