//! Composition root for the home karaoke system.

pub mod actor;
pub mod config;
pub mod download_worker;
pub mod library_worker;
pub mod loudness_worker;
pub mod lyrics_worker;
pub mod normalization_settings;
pub mod player_worker;
pub mod separator_worker;
pub mod tv_notices;
pub mod web;

#[cfg(test)]
mod actor_tests;
#[cfg(test)]
#[path = "../tests/phase1/scenario.rs"]
mod phase1;
#[cfg(test)]
mod player_worker_tests;
#[cfg(test)]
mod smoke_tests;

use std::{
    collections::BTreeSet,
    io::{self, Write as _},
    net::SocketAddr,
    path::Path,
    sync::Arc,
    time::Duration,
};

use karaoke_jobs::{Separator, YtDlp};
use karaoke_library::FileMediaStore;
use karaoke_protocol::{SessionToken, WireRole};
use thiserror::Error;
use tokio::{
    net::TcpListener,
    sync::{Semaphore, mpsc, watch},
    task::JoinSet,
    time::timeout,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{config::Config, web::Listener};

#[derive(Debug, Error)]
enum RunError {
    #[error("invalid server configuration")]
    Config(#[from] config::ConfigError),
    #[error("cannot bind {address}")]
    Listen {
        address: SocketAddr,
        source: io::Error,
    },
    #[error("listener or shutdown signal failed")]
    Io(#[from] io::Error),
    #[error("cannot generate a session invitation")]
    Invitation,
    #[error("cannot encode the configured guest join URL as a QR code")]
    JoinQr(#[from] qrcode::types::QrError),
    #[error("server worker failed")]
    Worker(#[from] tokio::task::JoinError),
    #[error("workers did not shut down in time")]
    ShutdownTimeout,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), RunError> {
    tracing_subscriber::fmt().with_writer(io::stderr).init();
    run(Config::load()?).await
}

async fn bind(address: SocketAddr) -> Result<TcpListener, RunError> {
    TcpListener::bind(address)
        .await
        .map_err(|source| RunError::Listen { address, source })
}

fn new_invitation(origin: &str) -> Result<(SessionToken, String), RunError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_error| RunError::Invitation)?;
    let invitation = SessionToken::new(bytes);
    Ok((
        invitation,
        format!("{origin}/#invite={}", String::from(invitation)),
    ))
}

async fn run(config: Config) -> Result<(), RunError> {
    let guest = bind(config.guest.bind).await?;
    let host = bind(config.host.bind).await?;
    let (invitation, join_url) = new_invitation(&config.guest.origin)?;
    let tv_routes = tv_routes(&config, &join_url).await?;
    let shutdown = CancellationToken::new();
    let connections = TaskTracker::new();
    let (tx, rx) = mpsc::channel(actor::MAILBOX_CAPACITY);
    let mut workers = JoinSet::new();
    let downloader = checked_downloader(&config).await;
    let separator = checked_separator(&config).await;
    start_actor(
        &mut workers,
        &shutdown,
        (tx.clone(), rx),
        (&config, &join_url),
        (downloader.clone(), separator),
    )
    .await;
    let search_permits = Arc::new(Semaphore::new(2));
    for (listener, endpoint, role) in [
        (guest, config.guest, WireRole::Guest),
        (host, config.host, WireRole::Host),
    ] {
        let bind_address = listener.local_addr()?;
        tracing::info!(%bind_address, origin = %endpoint.origin, ?role, "listener started");
        let web = web::router_with_youtube(
            Listener {
                endpoint,
                role,
                invitation,
                actor: tx.clone(),
                shutdown: shutdown.clone(),
                connections: connections.clone(),
                debug_state: config.debug_state,
            },
            downloader.as_ref(),
            &search_permits,
        );
        let web = match role {
            WireRole::Host => web.merge(tv_routes.clone()),
            WireRole::Guest => web,
        };
        let stop = shutdown.clone();
        workers.spawn(async move {
            axum::serve(
                listener,
                web.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(stop.cancelled_owned())
            .await
        });
    }
    finish(workers, shutdown, connections).await
}

async fn finish(
    mut workers: JoinSet<io::Result<()>>,
    shutdown: CancellationToken,
    connections: TaskTracker,
) -> Result<(), RunError> {
    let outcome = tokio::select! {
        signal = shutdown_signal() => signal.map_err(RunError::Io),
        () = shutdown.cancelled() => Ok(()),
        worker = workers.join_next() => worker.map_or(Ok(()), worker_result),
    };
    shutdown.cancel();
    let drained = timeout(Duration::from_secs(5), drain(&mut workers, &connections)).await;
    outcome?;
    drained.map_err(|_elapsed| RunError::ShutdownTimeout)?
}

// Both signal receivers are cancellation safe when the worker branch wins.
async fn shutdown_signal() -> io::Result<()> {
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result,
        _ = terminate.recv() => Ok(()),
    }
}

async fn tv_routes(config: &Config, join_url: &str) -> Result<axum::Router, RunError> {
    let startup_host_origin = config.startup_qr.then_some(config.host.origin.as_str());
    let (routes, banner) = web::tv_routes(join_url, &config.host, startup_host_origin)?;
    if config.startup_qr {
        show_startup_qr(banner).await;
    }
    Ok(routes)
}

async fn show_startup_qr(banner: Option<String>) {
    let Some(banner) = banner else {
        tracing::warn!("startup QR needs a LAN guest origin");
        return;
    };
    let written =
        tokio::task::spawn_blocking(move || io::stdout().write_all(banner.as_bytes())).await;
    match written {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!(%error, "could not write startup QR"),
        Err(error) => tracing::warn!(%error, "startup QR output task failed"),
    }
}

async fn checked_downloader(config: &Config) -> Option<Arc<YtDlp>> {
    let (root, binary) = config.library_root.as_ref().zip(config.yt_dlp.as_ref())?;
    YtDlp::check(root.into(), binary.clone())
        .await
        .map(Arc::new)
}

async fn checked_separator(config: &Config) -> Option<Separator> {
    let (root, separator) = config
        .library_root
        .as_ref()
        .zip(config.separator.as_ref())?;
    let persistent = separator
        .persistent
        .as_ref()
        .map(|(path, key)| (path.as_path(), key.as_str()));
    match Separator::check(
        separator.executable.clone(),
        Path::new(root),
        persistent,
        separator.budget,
    )
    .await
    {
        Ok(separator) => Some(separator),
        Err(error) => {
            tracing::warn!(%error, "vocal separator unavailable");
            None
        }
    }
}

fn start_download_worker(
    workers: &mut JoinSet<io::Result<()>>,
    shutdown: &CancellationToken,
    tx: &mpsc::Sender<actor::Message>,
    downloader: Arc<YtDlp>,
    scan_generation: watch::Sender<u64>,
) -> actor::DownloadChannels {
    let (jobs, work) = mpsc::channel(1);
    let download_tx = tx.clone();
    let stop = shutdown.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        download_worker::run(downloader.as_ref(), work, &download_tx, &stop, &runtime);
        Ok(())
    });
    actor::DownloadChannels {
        work: jobs,
        scan_generation,
    }
}

async fn start_actor(
    workers: &mut JoinSet<io::Result<()>>,
    shutdown: &CancellationToken,
    (tx, rx): (mpsc::Sender<actor::Message>, mpsc::Receiver<actor::Message>),
    (config, join_url): (&Config, &str),
    (downloader, separator): (Option<Arc<YtDlp>>, Option<Separator>),
) {
    if let Some(root) = config.library_root.as_deref() {
        start_library_actor(
            workers,
            shutdown,
            (tx, rx),
            (config, join_url, FileMediaStore::new(root.into())),
            (downloader, separator),
        )
        .await;
    } else {
        let actor_shutdown = shutdown.clone();
        workers.spawn(async move {
            actor::run(rx, actor_shutdown, BTreeSet::new()).await;
            Ok(())
        });
    }
}

async fn start_library_actor(
    workers: &mut JoinSet<io::Result<()>>,
    shutdown: &CancellationToken,
    (tx, rx): (mpsc::Sender<actor::Message>, mpsc::Receiver<actor::Message>),
    (config, join_url, store): (&Config, &str, FileMediaStore),
    (downloader, separator): (Option<Arc<YtDlp>>, Option<Separator>),
) {
    let (actor_shutdown, volume) = (shutdown.clone(), config.volume);
    let (playback, desired) = watch::channel(player_worker::Desired::default());
    let (seeks, seek_requests) = mpsc::channel(8);
    let (tuning, tuning_requests) = mpsc::channel(8);
    let video_timing = start_video_timing(workers, &store).await;
    let subtitle_settings = start_subtitle_settings(workers, &store).await;
    let normalization_settings = normalization_settings::start(workers, &store).await;
    // Workers independently open paths relative to this configured root.
    let (generation, seen) = watch::channel(0);
    let library = start_library_worker(workers, shutdown, &tx, &store, seen);
    let download = downloader
        .map(|downloader| start_download_worker(workers, shutdown, &tx, downloader, generation));
    let (preparation, audio) = separator
        .map(|separator| {
            separator_worker::start(
                workers,
                separator,
                store.clone(),
                tx.clone(),
                shutdown.clone(),
            )
        })
        .unzip();
    let (normalization, screen, lyrics) = start_player_worker(
        workers,
        (store, audio),
        (config.mpv.clone(), join_url),
        player_worker::Controls {
            desired,
            seeks: Some(seek_requests),
            tuning: Some(tuning_requests),
        },
        (tx, shutdown.clone()),
    );
    workers.spawn(async move {
        actor::run_with_workers(
            rx,
            actor_shutdown,
            actor::LibraryWorkers {
                requests: library.scans,
                player: playback,
                volume,
                download,
                separator: preparation,
                rename: Some(library.renames),
                delete: Some(library.deletes),
                normalization: Some(normalization),
                normalization_settings,
                video_timing,
                subtitle_settings,
                screen,
                lyrics: Some(lyrics),
            },
            Some(seeks),
            Some(tuning),
        )
        .await;
        Ok(())
    });
}

async fn start_video_timing(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<player_worker::remembered::persistence::Persistence> {
    use player_worker::remembered::persistence;
    let source = store.clone();
    let offsets = match tokio::task::spawn_blocking(move || persistence::load(&source)).await {
        Ok(offsets) => offsets,
        Err(error) => {
            tracing::warn!(%error, "could not load video timing");
            return None;
        }
    };
    let (sender, receiver) = watch::channel(offsets.clone());
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        persistence::run(&store, &runtime, receiver);
        Ok(())
    });
    Some((offsets, sender))
}

async fn start_subtitle_settings(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<player_worker::remembered::subtitles::Persistence> {
    use player_worker::remembered::subtitles;
    let source = store.clone();
    let choices = match tokio::task::spawn_blocking(move || subtitles::load(&source)).await {
        Ok(choices) => choices,
        Err(error) => {
            tracing::warn!(%error, "could not load subtitle settings");
            return None;
        }
    };
    let (sender, receiver) = watch::channel(choices.clone());
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        subtitles::run(&store, &runtime, receiver);
        Ok(())
    });
    Some((choices, sender))
}

fn start_player_worker(
    workers: &mut JoinSet<io::Result<()>>,
    media: (FileMediaStore, Option<player_worker::AudioInput>),
    (options, join_url): (karaoke_player::MpvOptions, &str),
    controls: player_worker::Controls,
    lifetime: (mpsc::Sender<actor::Message>, CancellationToken),
) -> (
    actor::NormalizationChannels,
    actor::TvChannels,
    actor::LyricsWorkers,
) {
    let (store, audio) = media;
    let (actor, shutdown) = lifetime;
    let (lyrics, installs) = start_lyrics_worker(workers, &actor, &shutdown);
    let analyzer = loudness_worker::start(
        workers,
        store.clone(),
        audio.as_ref().map(player_worker::AudioInput::separator),
        actor.clone(),
        shutdown.clone(),
    );
    let (normalization, plans) = watch::channel(player_worker::normalization::Plan::default());
    let (join_qr, overlay) = start_join_qr(join_url, options.output);
    let (notices, notice_board) = mpsc::channel(tv_notices::CHANNEL_CAPACITY);
    let notice_board = player_worker::TvNotices::new(notice_board);
    workers.spawn_blocking(move || {
        let sources = player_worker::Sources {
            store: &store,
            audio,
        };
        player_worker::run_with_normalization(
            sources,
            options,
            (
                controls,
                Some(plans),
                overlay,
                Some(installs),
                Some(notice_board),
            ),
            &actor,
            &shutdown,
        )
    });
    let screen = actor::TvChannels {
        join_qr,
        notices: Some(notices),
    };
    ((analyzer, normalization), screen, lyrics)
}

fn start_join_qr(
    join_url: &str,
    output: karaoke_player::MpvOutput,
) -> (
    Option<watch::Sender<bool>>,
    Option<player_worker::JoinQrOverlay>,
) {
    match web::join_qr_overlay(join_url) {
        Ok(Some(drawing)) => {
            let idle = if output == karaoke_player::MpvOutput::Fullscreen {
                match web::idle_qr_overlay(join_url) {
                    Ok(idle) => idle,
                    Err(error) => {
                        tracing::warn!(%error, "could not create idle QR overlay");
                        None
                    }
                }
            } else {
                None
            };
            let (sender, receiver) = watch::channel(false);
            (
                Some(sender),
                Some(player_worker::JoinQrOverlay::new(receiver, drawing, idle)),
            )
        }
        Ok(None) => (None, None),
        Err(error) => {
            tracing::warn!(%error, "could not create join QR overlay");
            (None, None)
        }
    }
}

struct LibraryChannels {
    scans: mpsc::Sender<()>,
    renames: mpsc::Sender<karaoke_library::SongRename>,
    deletes: mpsc::Sender<karaoke_core::SongId>,
}

fn start_library_worker(
    workers: &mut JoinSet<io::Result<()>>,
    shutdown: &CancellationToken,
    actor: &mpsc::Sender<actor::Message>,
    store: &FileMediaStore,
    generation: watch::Receiver<u64>,
) -> LibraryChannels {
    let (requests, scans) = mpsc::channel(1);
    let (rename, renames) = mpsc::channel(1);
    let (delete, deletes) = mpsc::channel(1);
    let work = library_worker::Requests {
        scans,
        renames,
        deletes,
        runtime: tokio::runtime::Handle::current(),
    };
    let shutdown = shutdown.clone();
    let actor = actor.clone();
    let store = store.clone();
    workers.spawn_blocking(move || {
        library_worker::run_versioned(&store, work, &actor, &shutdown, &generation);
        Ok(())
    });
    LibraryChannels {
        scans: requests,
        renames: rename,
        deletes: delete,
    }
}

fn worker_result(result: Result<io::Result<()>, tokio::task::JoinError>) -> Result<(), RunError> {
    result??;
    Ok(())
}

async fn drain(
    workers: &mut JoinSet<io::Result<()>>,
    connections: &TaskTracker,
) -> Result<(), RunError> {
    let mut result = Ok(());
    while let Some(worker) = workers.join_next().await {
        result = result.and_then(|()| worker_result(worker));
    }
    connections.close();
    connections.wait().await;
    result
}

fn start_lyrics_worker(
    workers: &mut JoinSet<io::Result<()>>,
    actor: &mpsc::Sender<actor::Message>,
    shutdown: &CancellationToken,
) -> (
    actor::LyricsWorkers,
    mpsc::Receiver<player_worker::lyrics::Install>,
) {
    let (lookup, lookups) = mpsc::channel(1);
    let (install, installs) = mpsc::channel(1);
    workers.spawn(lyrics_worker::run(lookups, actor.clone(), shutdown.clone()));
    ((lookup, install), installs)
}
