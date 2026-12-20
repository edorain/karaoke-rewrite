use std::{io, net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use karaoke_jobs::YtDlp;
use karaoke_protocol::{YouTubeQuery, YouTubeResult, encode_youtube};
use tokio::sync::Semaphore;

use super::{Listener, authorized, participant_authenticated};

#[derive(Clone)]
pub(super) struct SearchListener {
    pub(super) listener: Listener,
    pub(super) downloader: Arc<YtDlp>,
    pub(super) permits: Arc<Semaphore>,
}

pub(super) fn router(state: SearchListener) -> Router {
    Router::new()
        .route("/youtube/search", post(search))
        .with_state(state)
}

pub(super) async fn search(
    State(state): State<SearchListener>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(query): Query<YouTubeQuery>,
) -> Response {
    if !authorized(&state.listener, peer, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !participant_authenticated(&state.listener, &headers).await {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let terms = query.q.trim();
    if terms.is_empty()
        || terms.chars().take(129).count() > 128
        || query.q.chars().any(char::is_control)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Ok(_permit) = state.permits.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let matches = match state
        .downloader
        .search(terms, &state.listener.shutdown)
        .await
    {
        Ok(matches) => matches,
        Err(error) => {
            tracing::debug!(%error, "YouTube search failed");
            let status = if error.kind() == io::ErrorKind::TimedOut {
                StatusCode::GATEWAY_TIMEOUT
            } else if error.kind() == io::ErrorKind::Interrupted {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::BAD_GATEWAY
            };
            return status.into_response();
        }
    };
    let results: Vec<_> = matches
        .into_iter()
        .map(|item| YouTubeResult {
            title: item.title,
            url: item.video.watch_url(),
        })
        .collect();
    match encode_youtube(&results) {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            body,
        )
            .into_response(),
        Err(error) => {
            tracing::warn!(%error, "YouTube search response could not be serialized");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
