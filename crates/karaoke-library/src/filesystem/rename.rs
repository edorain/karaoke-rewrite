use std::{
    collections::BTreeMap,
    fs::{File, Metadata},
    io::{self, Read as _, Write as _},
    os::fd::{AsFd, BorrowedFd},
    os::unix::fs::MetadataExt,
};

use camino::Utf8Path;
use karaoke_core::SongId;
use rustix::fs::{self, AtFlags, Dir, Mode, OFlags, RenameFlags};

use super::{FileMediaStore, is_mp4, open_media};

/// A validated rename within one library directory, preserving the media extension.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SongRename {
    source: SongId,
    destination: SongId,
    title: String,
}

impl SongRename {
    /// Builds a rename from an MP4 ID and a new filename stem of up to 251 UTF-8 bytes.
    #[must_use]
    pub fn new(source: SongId, title: String) -> Option<Self> {
        let path = Utf8Path::new(source.as_str());
        if !is_mp4(path)
            || title.trim().is_empty()
            || matches!(title.as_str(), "." | "..")
            || title.len() > 251
            || title
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '/' | '\\'))
        {
            return None;
        }
        let stem = path.file_stem()?;
        let suffix = crate::download_title(stem)
            .and_then(|original| stem.strip_prefix(original))
            .unwrap_or("");
        let filename = format!("{title}{suffix}.{}", path.extension()?);
        if filename.len() > 255 {
            return None;
        }
        let destination = SongId::new(path.with_file_name(filename).into_string())?;
        Some(Self {
            source,
            destination,
            title,
        })
    }

    /// The current path-based ID.
    #[must_use]
    pub const fn source(&self) -> &SongId {
        &self.source
    }

    /// The ID to publish after the rename succeeds.
    #[must_use]
    pub const fn destination(&self) -> &SongId {
        &self.destination
    }

    /// The original spelling of the requested title.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }
}

/// A local subtitle's filename and contained file descriptor, or an individual error.
pub type SubtitleCandidate = io::Result<(String, File)>;

type CompanionCandidates = (BTreeMap<String, usize>, Vec<String>);

impl FileMediaStore {
    /// Opens eligible timed lyric companions without following symbolic links.
    ///
    /// Individual invalid companions are returned as errors so other tracks remain usable.
    ///
    /// # Errors
    /// Returns an error if the source directory cannot be inspected.
    pub fn local_subtitles(&self, song: &SongId) -> io::Result<Vec<SubtitleCandidate>> {
        let source = Utf8Path::new(song.as_str());
        let stem = source.file_stem().ok_or(io::ErrorKind::InvalidInput)?;
        let parent = source.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let directory = self.open_parent(parent)?;
        let directory = directory.as_fd();
        let (videos, mut names) = companion_candidates(directory, stem, None)?;
        let source = self.open_song(song)?.metadata()?;
        let version = source_key(&source);
        names.extend(private_lyrics(directory, &source)?);
        Ok(names
            .into_iter()
            .filter(|name| {
                retrieved_suffix(name, stem)
                    .is_none_or(|suffix| suffix.ends_with(&format!("-{version}.lrc")))
            })
            .take(32)
            .map(|name| {
                if !name.starts_with(".karaoke-lrclib-") && ambiguous(&videos, stem, &name) {
                    return Err(io::Error::other(format!(
                        "ambiguous lyric companion: {name}"
                    )));
                }
                let file = open_media(directory, Utf8Path::new(&name))
                    .map_err(|error| io::Error::other(format!("{name}: {error}")))?;
                Ok((name, file))
            })
            .collect())
    }

    /// Installs a provider track without replacing an existing file.
    /// The filename includes the source version so replacement retires old lyrics.
    ///
    /// # Errors
    /// Returns an error if the source has changed, the name is ambiguous or installation fails.
    pub fn install_lyrics(
        &self,
        song: &SongId,
        source: &Metadata,
        id: u64,
        text: &str,
    ) -> io::Result<(String, File)> {
        let path = Utf8Path::new(song.as_str());
        let stem = path.file_stem().ok_or(io::ErrorKind::InvalidInput)?;
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let version = source_key(source);
        let companion = format!("{stem}.lrclib-{id}-{version}.lrc");
        let private = format!(".karaoke-lrclib-{version}-{id}.lrc");
        let directory = self.open_parent(parent)?;
        let directory = directory.as_fd();
        let (videos, mut names) = companion_candidates(directory, stem, None)?;
        let private_names = private_lyrics(directory, source)?;
        let name = if companion.len() > 247 || private_names.contains(&private) {
            private
        } else {
            companion
        };
        names.extend(private_names);
        if ambiguous(&videos, stem, &name)
            || text.len() > 1024 * 1024
            || source_key(&self.open_song(song)?.metadata()?) != version
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if let Ok(file) = open_media(directory, Utf8Path::new(&name)) {
            let mut existing = String::new();
            file.try_clone()?
                .take(1024 * 1024 + 1)
                .read_to_string(&mut existing)?;
            if existing == text {
                return Ok((name.clone(), open_media(directory, Utf8Path::new(&name))?));
            }
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        check_lyric_capacity(&names, stem, &version)?;
        let (staging, fd) = lyric_staging(directory, &name)?;
        let result = (|| {
            let mut file = File::from(fd);
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            if source_key(&self.open_song(song)?.metadata()?) != version {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            fs::renameat_with(
                directory,
                staging.as_str(),
                directory,
                name.as_str(),
                RenameFlags::NOREPLACE,
            )?;
            fs::fsync(directory)?;
            Ok((name.clone(), open_media(directory, Utf8Path::new(&name))?))
        })();
        if result.is_err() {
            match fs::unlinkat(directory, staging.as_str(), AtFlags::empty()) {
                Ok(()) | Err(rustix::io::Errno::NOENT) => (),
                Err(error) => return Err(error.into()),
            }
        }
        result
    }

    /// Renames an MP4 and its same-stem subtitles without overwriting any path.
    ///
    /// # Errors
    ///
    /// Returns an I/O error for collisions, ambiguous companions, or inaccessible paths.
    /// If a move fails, earlier moves are rolled back. An `Other` error reports a rollback failure.
    pub fn rename_song(&self, rename: &SongRename) -> io::Result<()> {
        let old = Utf8Path::new(rename.source().as_str());
        let new = Utf8Path::new(rename.destination().as_str());
        let (Some(parent), Some(source), Some(stem), Some(destination), Some(destination_stem)) = (
            old.parent(),
            old.file_name(),
            old.file_stem(),
            new.file_name(),
            new.file_stem(),
        ) else {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        };
        let directory = self.open_parent(parent)?;
        let directory = directory.as_fd();
        open_media(directory, Utf8Path::new(source))?;
        if source == destination {
            return Ok(());
        }
        check_vacant(directory, destination)?;
        let mut moves = Vec::new();
        for name in companions(directory, stem, Some(destination_stem))? {
            let suffix = subtitle_suffix(&name, stem)
                .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
            let target = renamed_companion(&name, stem, destination_stem, suffix);
            check_vacant(directory, &target)?;
            moves.push((name, target));
        }
        moves.push((source.to_owned(), destination.to_owned()));
        move_files(directory, &moves)
    }
}

pub(super) fn companions(
    directory: BorrowedFd<'_>,
    old: &str,
    new: Option<&str>,
) -> io::Result<Vec<String>> {
    let (videos, subtitles) = companion_candidates(directory, old, new)?;
    for name in &subtitles {
        let Some(suffix) = subtitle_suffix(name, old) else {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        };
        if ambiguous(&videos, old, name) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        if new.is_some_and(|stem| {
            Utf8Path::new(&format!("{stem}{suffix}"))
                .file_stem()
                .is_some_and(|stem| videos.contains_key(stem))
        }) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        open_media(directory, Utf8Path::new(name))?;
    }
    Ok(subtitles)
}

fn companion_candidates(
    directory: BorrowedFd<'_>,
    old: &str,
    new: Option<&str>,
) -> io::Result<CompanionCandidates> {
    let mut videos = BTreeMap::<String, usize>::new();
    let mut subtitles = Vec::new();
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        let path = Utf8Path::new(name);
        if let Some(stem) = path.file_stem().filter(|_| is_mp4(path)) {
            let count = videos.entry(stem.to_owned()).or_default();
            *count = count.saturating_add(1);
        }
        if subtitle_suffix(name, old).is_some()
            || new.is_some_and(|stem| subtitle_suffix(name, stem).is_some())
        {
            subtitles.push(name.to_owned());
        }
    }

    subtitles.sort_unstable();
    Ok((videos, subtitles))
}

fn ambiguous(videos: &BTreeMap<String, usize>, stem: &str, name: &str) -> bool {
    videos.get(stem).is_some_and(|count| *count > 1)
        || Utf8Path::new(name)
            .file_stem()
            .is_some_and(|other| other != stem && videos.contains_key(other))
}

fn subtitle_suffix<'a>(name: &'a str, stem: &str) -> Option<&'a str> {
    let suffix = name.strip_prefix(stem)?;
    let (tag, extension) = suffix.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    if !matches!(extension.as_str(), "srt" | "vtt" | "ass" | "ssa" | "lrc") {
        return None;
    }
    if tag.is_empty()
        || tag.strip_prefix('.').is_some_and(language_tag)
        || retrieved_suffix(name, stem).is_some()
    {
        return Some(suffix);
    }
    None
}

fn renamed_companion(name: &str, old: &str, new: &str, suffix: &str) -> String {
    let target = format!("{new}{suffix}");
    if target.len() > 247
        && let Some(retrieved) = retrieved_suffix(name, old)
        && let Some((id, version)) = retrieved
            .strip_suffix(".lrc")
            .and_then(|value| value.split_once('-'))
    {
        return format!(".karaoke-lrclib-{version}-{id}.lrc");
    }
    target
}

fn retrieved_suffix<'a>(name: &'a str, stem: &str) -> Option<&'a str> {
    let suffix = name.strip_prefix(stem)?.strip_prefix(".lrclib-")?;
    let key = suffix.strip_suffix(".lrc")?;
    key.bytes()
        .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
        .then_some(suffix)
}

fn source_key(source: &Metadata) -> String {
    format!(
        "{:x}-{:x}-{:x}-{:x}-{:x}",
        source.dev(),
        source.ino(),
        source.len(),
        source.mtime(),
        source.mtime_nsec()
    )
}

fn language_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    parts.next().is_some_and(|part| {
        matches!(part.len(), 2 | 3) && part.bytes().all(|byte| byte.is_ascii_alphabetic())
    }) && parts.all(|part| {
        (1..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn check_vacant(directory: BorrowedFd<'_>, name: &str) -> io::Result<()> {
    match fs::statat(directory, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => Err(io::Error::from(io::ErrorKind::AlreadyExists)),
        Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn move_files(directory: BorrowedFd<'_>, moves: &[(String, String)]) -> io::Result<()> {
    move_between(directory, directory, moves)
}

pub(super) fn move_between(
    source: BorrowedFd<'_>,
    destination: BorrowedFd<'_>,
    moves: &[(String, String)],
) -> io::Result<()> {
    let mut completed = Vec::new();
    for (from, to) in moves {
        if let Err(error) = fs::renameat_with(source, from, destination, to, RenameFlags::NOREPLACE)
        {
            let mut rollback = Ok(());
            for (from, to) in completed.into_iter().rev() {
                if let Err(rollback_error) =
                    fs::renameat_with(destination, to, source, from, RenameFlags::NOREPLACE)
                {
                    rollback = Err(io::Error::other(format!(
                        "rename failed ({error}); could not restore a moved file ({rollback_error})"
                    )));
                }
            }
            rollback?;
            return Err(error.into());
        }
        completed.push((from.as_str(), to.as_str()));
    }
    Ok(())
}

pub(super) fn private_lyrics(
    directory: BorrowedFd<'_>,
    source: &Metadata,
) -> io::Result<Vec<String>> {
    let prefix = format!(".karaoke-lrclib-{}-", source_key(source));
    let mut names = Vec::new();
    for entry in Dir::read_from(directory)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if name
            .strip_prefix(&prefix)
            .and_then(|suffix| suffix.strip_suffix(".lrc"))
            .is_some_and(|id| id.parse::<u64>().is_ok())
        {
            names.push(name.to_owned());
        }
    }
    names.sort_unstable();
    Ok(names)
}

fn check_lyric_capacity(names: &[String], stem: &str, version: &str) -> io::Result<()> {
    if names
        .iter()
        .filter(|name| {
            retrieved_suffix(name, stem)
                .is_none_or(|suffix| suffix.ends_with(&format!("-{version}.lrc")))
        })
        .take(32)
        .count()
        >= 32
    {
        return Err(io::ErrorKind::StorageFull.into());
    }
    Ok(())
}

fn lyric_staging(
    directory: BorrowedFd<'_>,
    name: &str,
) -> io::Result<(String, std::os::fd::OwnedFd)> {
    for attempt in 0..32_u32 {
        let staging = format!("{name}.new-{attempt}");
        match fs::openat(
            directory,
            staging.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        ) {
            Ok(fd) => return Ok((staging, fd)),
            Err(rustix::io::Errno::EXIST) => (),
            Err(error) => return Err(error.into()),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use std::{fs, io, os::fd::AsFd};

    use super::move_files;

    #[test]
    fn a_later_move_failure_restores_already_moved_companions() {
        let root = tempfile::tempdir().expect("temporary library");
        let directory = fs::File::open(root.path()).expect("open directory");
        fs::write(root.path().join("Old.srt"), "captions").expect("write captions");
        fs::write(root.path().join("New.mp4"), "existing video").expect("write video");
        fs::write(root.path().join("Old.mp4"), "old video").expect("write original video");
        let steps = [
            ("Old.srt".to_owned(), "New.srt".to_owned()),
            ("Old.mp4".to_owned(), "New.mp4".to_owned()),
        ];
        assert_eq!(
            move_files(directory.as_fd(), &steps)
                .expect_err("destination appeared")
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            fs::read_to_string(root.path().join("Old.srt")).expect("restored captions"),
            "captions"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("New.mp4")).expect("untouched video"),
            "existing video"
        );
        assert!(!root.path().join("New.srt").exists());
    }
}
