//! Blocking local library scan worker.

use std::io;

use karaoke_library::{Catalog, FileMediaStore, ScanReport, ScanWarning};
use tokio::sync::mpsc;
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

pub(crate) fn run(
    store: &FileMediaStore,
    mut requests: mpsc::Receiver<()>,
    actor: &mpsc::Sender<Message>,
    shutdown: &CancellationToken,
) {
    while !shutdown.is_cancelled() {
        let report = store.scan_until(&|| shutdown.is_cancelled());
        if shutdown.is_cancelled() {
            break;
        }
        trace_scan(&report);
        // Blocking sends are confined to this worker. Dropping the actor's
        // mailbox during shutdown releases a worker waiting for capacity.
        if actor
            .blocking_send(Message::LibraryScanned(report.map(Scanned::from)))
            .is_err()
            || requests.blocking_recv().is_none()
        {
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
