use axum::{
    body::Body,
    http::header,
    response::{IntoResponse, Response},
};
// D22: the guest page, the LAN Host page and the loopback Host page are one document.
// Host mode reveals the components marked `data-host` once the connection is granted Host.
const PAGE: &str = include_str!("../../assets/karaoke.html");
const STYLESHEET: &str = include_str!("../../assets/karaoke.css");
const PHONE: &str = include_str!("../../assets/phone.mjs");
const SESSION: &str = include_str!("../../assets/session.mjs");
const LOCALIZATION: &str = include_str!("../../assets/localization.mjs");
const LAYERS_SCRIPT: &str = include_str!("../../assets/layers.mjs");
/// Modules that `phone.mjs` imports, served from `/assets/` under the same names.
pub(super) const PHONE_MODULES: [(&str, &str); 5] = [
    ("/assets/toast.mjs", include_str!("../../assets/toast.mjs")),
    (
        "/assets/queue-drag.mjs",
        include_str!("../../assets/queue-drag.mjs"),
    ),
    (
        "/assets/normalization-controls.mjs",
        include_str!("../../assets/normalization-controls.mjs"),
    ),
    (
        "/assets/format.mjs",
        include_str!("../../assets/format.mjs"),
    ),
    (
        "/assets/youtube.mjs",
        include_str!("../../assets/youtube.mjs"),
    ),
];
const GUEST_STYLESHEET_PATH: &str = "/assets/karaoke.css";
const LOCAL_TV_PLACEHOLDER: &str = "<!--local-tv-link-->";
const LOCAL_TV_LINK: &str =
    r#"<a id="local-tv-link" class="wide soft mode-link" href="/tv">Open TV display</a>"#;

pub(super) fn page() -> Response {
    asset("text/html; charset=utf-8", PAGE.into())
}

pub(super) fn host_page() -> Response {
    asset(
        "text/html; charset=utf-8",
        PAGE.replace(GUEST_STYLESHEET_PATH, "/assets/host.css")
            .replace(r#"class="guest-phone""#, r#"class="local-host""#)
            .replace(LOCAL_TV_PLACEHOLDER, LOCAL_TV_LINK)
            .into(),
    )
}

pub(super) fn lan_host_page() -> Response {
    asset(
        "text/html; charset=utf-8",
        PAGE.replace(GUEST_STYLESHEET_PATH, "/host/assets/host.css")
            .into(),
    )
}

pub(super) fn host_stylesheet() -> Response {
    asset("text/css; charset=utf-8", STYLESHEET.into())
}

pub(super) fn guest_stylesheet() -> Response {
    asset("text/css; charset=utf-8", STYLESHEET.into())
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

pub(super) fn layers_script() -> Response {
    asset("text/javascript; charset=utf-8", LAYERS_SCRIPT.into())
}

pub(super) fn module_script(source: &'static str) -> Response {
    asset("text/javascript; charset=utf-8", source.into())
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
