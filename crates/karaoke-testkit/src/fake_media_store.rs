use std::io;

use karaoke_library::{MediaStore, ScanReport};

/// A media store that returns the configured scan report or root error.
#[derive(Debug, Default)]
pub struct FakeMediaStore {
    report: ScanReport,
    failure: Option<io::ErrorKind>,
}

impl FakeMediaStore {
    /// Replaces the catalog and clears any configured failure.
    pub fn set_report(&mut self, report: ScanReport) {
        self.report = report;
        self.failure = None;
    }

    /// Makes scans fail with the given error until another report is set.
    pub const fn fail_with(&mut self, kind: io::ErrorKind) {
        self.failure = Some(kind);
    }
}

impl MediaStore for FakeMediaStore {
    fn scan(&self) -> io::Result<ScanReport> {
        if let Some(kind) = self.failure {
            return Err(io::Error::from(kind));
        }
        // Each caller receives an owned replacement while the fixture stays reusable.
        Ok(self.report.clone())
    }
}
