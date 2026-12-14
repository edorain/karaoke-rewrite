//! Blocking local library scan worker.

use std::io;

use karaoke_library::{Catalog, FileMediaStore, ScanReport, ScanWarning};
use tokio::sync::{mpsc, watch};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::actor::Message;

#[cfg(test)]
mod tests;

pub(crate) struct Scanned {
    pub(crate) catalog: Catalog,
    pub(crate) warnings: Vec<ScanWarning>,
}

impl From<ScanReport> for Scanned {
    fn from(report: ScanReport) -> Self {
        Self {
            catalog: Catalog::new(report.songs),
            warnings: report.warnings,
        }
    }
}

#[cfg(test)]
pub(crate) fn run(
    store: &FileMediaStore,
    requests: mpsc::Receiver<()>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) {
    scan_loop(store, requests, actor, shutdown, None);
}

pub(crate) fn run_versioned(
    store: &FileMediaStore,
    requests: mpsc::Receiver<()>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    generation: &watch::Receiver<u64>,
) {
    scan_loop(store, requests, actor, shutdown, Some(generation));
}

fn scan_loop(
    store: &FileMediaStore,
    mut requests: mpsc::Receiver<()>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
    generation: Option<&watch::Receiver<u64>>,
) {
    while !shutdown.is_cancelled() {
        let current = generation.map_or(0, |generation| *generation.borrow());
        let report = store.scan_until(&|| shutdown.is_cancelled());
        if shutdown.is_cancelled() {
            break;
        }
        trace_scan(&report);
        // Blocking sends are confined to this worker. Dropping the actor's
        // mailbox during shutdown releases a worker waiting for capacity.
        let scan = report.map(Scanned::from);
        #[cfg(test)]
        let message = if generation.is_none() {
            Message::LibraryScanned(scan)
        } else {
            Message::LibraryScannedAt(current, scan)
        };
        #[cfg(not(test))]
        let message = Message::LibraryScannedAt(current, scan);
        if actor.blocking_send(message).is_err() || requests.blocking_recv().is_none() {
            break;
        }
    }
}

fn trace_scan(report: &io::Result<ScanReport>) {
    match report {
        Ok(report) => {
            info!(
                songs = report.songs.len(),
                warnings = report.warnings.len(),
                "library scanned"
            );
            for warning in report.warnings.iter().take(20) {
                warn!(path = %warning.path.display(), reason = ?warning.reason, "library path skipped");
            }
        }
        Err(error) => warn!(%error, "library root scan failed; retaining previous catalog"),
    }
}
