use axum::{
    http::header,
    response::{IntoResponse, Response},
};

const PAGE: &str = include_str!("../../assets/phone.html");
const STYLESHEET: &str = include_str!("../../assets/karaoke.css");
const PHONE: &str = include_str!("../../assets/phone.mjs");
const SESSION: &str = include_str!("../../assets/session.mjs");

pub(super) fn page() -> Response {
    asset("text/html; charset=utf-8", PAGE)
}

pub(super) fn stylesheet() -> Response {
    asset("text/css; charset=utf-8", STYLESHEET)
}

pub(super) fn script() -> Response {
    asset("text/javascript; charset=utf-8", PHONE)
}

pub(super) fn session_script() -> Response {
    asset("text/javascript; charset=utf-8", SESSION)
}

pub(super) fn asset(content_type: &'static str, body: &'static str) -> Response {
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
