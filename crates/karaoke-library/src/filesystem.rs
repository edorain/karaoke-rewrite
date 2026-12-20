use std::{
    ffi::OsStr,
    fs::File,
    io,
    os::{
        fd::{AsFd, BorrowedFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::PathBuf,
};

use camino::{Utf8Path, Utf8PathBuf};
use karaoke_core::SongId;
use rustix::fs::{self, AtFlags, Dir, DirEntry, FileType, Mode, OFlags, ResolveFlags};

use crate::{MediaStore, ScanReport, ScanWarning, ScanWarningReason, Song};

mod delete;
mod rename;
mod video_timing;
pub use rename::{SongRename, SubtitleCandidate};

const DIRECTORY_FLAGS: OFlags = OFlags::DIRECTORY
    .union(OFlags::RDONLY)
    .union(OFlags::CLOEXEC);
const MEDIA_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOCTTY);
const CONTAINMENT: ResolveFlags = ResolveFlags::BENEATH
    .union(ResolveFlags::NO_SYMLINKS)
    .union(ResolveFlags::NO_MAGICLINKS);

/// Linux filesystem media store rooted at one configured directory.
#[derive(Clone, Debug)]
pub struct FileMediaStore {
    root: Utf8PathBuf,
}

impl FileMediaStore {
    /// Configures the library root without performing filesystem I/O.
    #[must_use]
    pub const fn new(root: Utf8PathBuf) -> Self {
        Self { root }
    }

    /// Opens an MP4 by its exact relative identity with containment checked by the kernel.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the root or file cannot be opened, any component is a
    /// symbolic link, or the source is no longer a regular MP4.
    pub fn open_song(&self, song: &SongId) -> io::Result<File> {
        let path = Utf8Path::new(song.as_str());
        if !is_mp4(path) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an MP4 path",
            ));
        }
        let root = self.open_root()?;
        open_media(root.as_fd(), path)
    }

    /// Scans the directory, checking for cancellation between paths.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the root fails or `Interrupted` when cancelled.
    pub fn scan_until(&self, cancelled: &dyn Fn() -> bool) -> io::Result<ScanReport> {
        check_cancelled(cancelled)?;
        let root = self.open_root()?;
        let mut scan = Scan {
            root: root.as_fd(),
            report: ScanReport::default(),
            pending: Vec::new(),
        };
        scan.visit(Utf8Path::new(""), Dir::read_from(&root)?, cancelled)?;
        while let Some(path) = scan.pending.pop() {
            check_cancelled(cancelled)?;
            let directory = open_beneath(scan.root, &path, DIRECTORY_FLAGS)
                .and_then(|fd| Dir::new(fd).map_err(io::Error::from));
            match directory {
                Ok(directory) => {
                    if let Err(error) = scan.visit(&path, directory, cancelled) {
                        check_cancelled(cancelled)?;
                        scan.warn(path.into_std_path_buf(), error_reason(&error));
                    }
                }
                Err(error) => scan.warn(path.into_std_path_buf(), error_reason(&error)),
            }
        }
        scan.report
            .songs
            .sort_unstable_by(|left, right| left.id.cmp(&right.id));
        scan.report
            .warnings
            .sort_unstable_by(|left, right| left.path.cmp(&right.path));
        Ok(scan.report)
    }

    fn open_parent(&self, parent: &Utf8Path) -> io::Result<OwnedFd> {
        let root = self.open_root()?;
        if parent.as_str().is_empty() {
            Ok(root)
        } else {
            open_beneath(root.as_fd(), parent, DIRECTORY_FLAGS)
        }
    }

    fn open_root(&self) -> io::Result<OwnedFd> {
        Ok(fs::open(
            self.root.as_std_path(),
            DIRECTORY_FLAGS | OFlags::NOFOLLOW,
            Mode::empty(),
        )?)
    }
}

impl MediaStore for FileMediaStore {
    fn scan(&self) -> io::Result<ScanReport> {
        self.scan_until(&|| false)
    }
}

struct Scan<'a> {
    root: BorrowedFd<'a>,
    report: ScanReport,
    pending: Vec<Utf8PathBuf>,
}

impl Scan<'_> {
    fn visit(
        &mut self,
        parent: &Utf8Path,
        mut directory: Dir,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        while let Some(entry) = directory.next() {
            check_cancelled(cancelled)?;
            let entry = entry?;
            self.inspect(parent, directory.fd()?, &entry);
        }
        Ok(())
    }

    fn inspect(&mut self, parent: &Utf8Path, directory: BorrowedFd<'_>, entry: &DirEntry) {
        let name = entry.file_name().to_bytes();
        if matches!(name, b"." | b"..") {
            return;
        }
        let Ok(name) = std::str::from_utf8(name) else {
            self.warn(
                parent.as_std_path().join(OsStr::from_bytes(name)),
                ScanWarningReason::NonUtf8,
            );
            return;
        };
        let path = parent.join(name);
        let kind = if entry.file_type() == FileType::Unknown {
            match fs::statat(directory, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                Err(error) => {
                    self.warn(path.into_std_path_buf(), error_reason(&error.into()));
                    return;
                }
            }
        } else {
            entry.file_type()
        };
        match kind {
            FileType::Directory => self.pending.push(path),
            FileType::Symlink => self.warn(path.into_std_path_buf(), ScanWarningReason::Symlink),
            FileType::RegularFile if is_mp4(&path) => self.add_song(path),
            FileType::RegularFile
            | FileType::Fifo
            | FileType::Socket
            | FileType::CharacterDevice
            | FileType::BlockDevice
            | FileType::Unknown => {}
        }
    }

    fn add_song(&mut self, path: Utf8PathBuf) {
        if let Err(error) = open_media(self.root, &path) {
            self.warn(path.into_std_path_buf(), error_reason(&error));
            return;
        }
        if let (Some(id), Some(title)) = (SongId::new(path.as_str().to_owned()), path.file_stem()) {
            self.report.songs.push(Song {
                id,
                title: title.to_owned(),
            });
        }
    }

    fn warn(&mut self, path: PathBuf, reason: ScanWarningReason) {
        self.report.warnings.push(ScanWarning { path, reason });
    }
}

fn check_cancelled(cancelled: &dyn Fn() -> bool) -> io::Result<()> {
    if cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "library scan cancelled",
        ));
    }
    Ok(())
}

fn error_reason(error: &io::Error) -> ScanWarningReason {
    if error.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) {
        ScanWarningReason::Symlink
    } else {
        ScanWarningReason::Unreadable(error.kind())
    }
}

fn is_mp4(path: &Utf8Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
}

fn open_beneath(root: BorrowedFd<'_>, path: &Utf8Path, flags: OFlags) -> io::Result<OwnedFd> {
    Ok(fs::openat2(
        root,
        path.as_std_path(),
        flags,
        Mode::empty(),
        CONTAINMENT,
    )?)
}

fn open_media(root: BorrowedFd<'_>, path: &Utf8Path) -> io::Result<File> {
    let fd = open_beneath(root, path, MEDIA_FLAGS)?;
    if FileType::from_raw_mode(fs::fstat(&fd)?.st_mode) != FileType::RegularFile {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular media file",
        ));
    }
    Ok(File::from(fd))
}
