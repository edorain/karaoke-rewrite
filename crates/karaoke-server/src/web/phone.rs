use axum::{
    body::Body,
    http::header,
    response::{IntoResponse, Response},
};
use karaoke_protocol::WireRole;

const HOST_PAGE: &str = include_str!("../../assets/phone.html");
const HOST_STYLESHEET: &str = include_str!("../../assets/karaoke.css");
const PHONE: &str = include_str!("../../assets/phone.mjs");
const SESSION: &str = include_str!("../../assets/session.mjs");
const GUEST_PAGE: &str = include_str!("../../assets/phone-preview.html");
const GUEST_STYLESHEET: &str = include_str!("../../assets/phone-preview.css");
const PREVIEW_SCRIPT: &str = include_str!("../../assets/phone-preview.mjs");
const LIBRARY_HERO: &[u8] = include_bytes!("../../assets/library-hero.webp");
const ADMIN_PREVIEW: &str = include_str!("../../assets/admin-preview.html");
const ADMIN_STYLESHEET: &str = concat!(
    include_str!("../../assets/phone-preview.css"),
    include_str!("../../assets/admin-preview.css"),
);

pub(super) fn page() -> Response {
    asset("text/html; charset=utf-8", GUEST_PAGE.into())
}

pub(super) fn host_page() -> Response {
    let page = HOST_PAGE.replace(
        "<!-- host navigation -->",
        concat!(
            r#"<a class="tv-link" href="/tv" target="_blank" rel="noopener">Open TV display</a>"#,
            r#"<a class="tv-link" href="/admin-preview">Preview new controls</a>"#,
        ),
    );
    asset("text/html; charset=utf-8", page.into())
}

pub(super) fn admin_preview() -> Response {
    asset("text/html; charset=utf-8", ADMIN_PREVIEW.into())
}

pub(super) fn admin_stylesheet() -> Response {
    asset("text/css; charset=utf-8", ADMIN_STYLESHEET.into())
}

pub(super) fn stylesheet(role: WireRole) -> Response {
    let css = match role {
        WireRole::Host => HOST_STYLESHEET,
        WireRole::Guest => GUEST_STYLESHEET,
    };
    asset("text/css; charset=utf-8", css.into())
}

pub(super) fn script() -> Response {
    asset("text/javascript; charset=utf-8", PHONE.into())
}

pub(super) fn session_script() -> Response {
    asset("text/javascript; charset=utf-8", SESSION.into())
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
