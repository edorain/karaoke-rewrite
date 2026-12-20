use std::{
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use camino::Utf8Path;
use karaoke_core::SongId;
use rustix::fs::{self, AtFlags, Mode};

use super::rename::{companions, move_between, private_lyrics};
use super::{DIRECTORY_FLAGS, FileMediaStore, is_mp4, open_beneath, open_media};

impl FileMediaStore {
    /// Deletes an MP4 and its unambiguously owned subtitles.
    ///
    /// # Errors
    ///
    /// Returns an error if the files cannot be staged. Earlier moves are
    /// restored on failure, with an `Other` error if restoration fails.
    /// After staging commits, a cleanup error is returned inside `Ok` so the
    /// caller can retire the path from the catalog and log the residue.
    pub fn delete_song(&self, song: &SongId) -> io::Result<Option<io::Error>> {
        let path = Utf8Path::new(song.as_str());
        let (Some(parent), Some(source), Some(stem)) =
            (path.parent(), path.file_name(), path.file_stem())
        else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        if !is_mp4(path) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let directory = self.open_parent(parent)?;
        let directory = directory.as_fd();
        let media = open_media(directory, Utf8Path::new(source))?;
        let mut files = companions(directory, stem, None)?;
        for name in private_lyrics(directory, &media.metadata()?)? {
            open_media(directory, Utf8Path::new(&name))?;
            files.push(name);
        }
        // Keep the video in its original location until all subtitles move.
        files.push(source.to_owned());
        let moves: Vec<_> = files
            .into_iter()
            .enumerate()
            .map(|(index, name)| (name, index.to_string()))
            .collect();
        let (name, staging) = staging_directory(directory)?;
        if let Err(error) = move_between(directory, staging.as_fd(), &moves) {
            // A failed rollback leaves the staged files available for recovery.
            return match fs::unlinkat(directory, &name, AtFlags::REMOVEDIR) {
                Ok(()) => Err(error),
                Err(cleanup) => Err(io::Error::other(format!(
                    "delete staging failed ({error}); could not remove {name} ({cleanup})"
                ))),
            };
        }
        Ok(purge(directory, &name, staging.as_fd(), &moves).err())
    }
}

fn staging_directory(directory: BorrowedFd<'_>) -> io::Result<(String, OwnedFd)> {
    for index in 0..128_u8 {
        let name = format!(".karaoke-delete-{index}");
        match fs::mkdirat(directory, &name, Mode::RWXU) {
            Ok(()) => {
                let staging = open_beneath(directory, Utf8Path::new(&name), DIRECTORY_FLAGS)?;
                return Ok((name, staging));
            }
            Err(rustix::io::Errno::EXIST) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(io::Error::other(
        "no available library deletion staging directory",
    ))
}

fn purge(
    directory: BorrowedFd<'_>,
    name: &str,
    staging: BorrowedFd<'_>,
    moves: &[(String, String)],
) -> io::Result<()> {
    // Staged files have extensionless names so they cannot enter the catalog.
    for (_, file) in moves {
        fs::unlinkat(staging, file, AtFlags::empty())
            .map_err(|error| io::Error::other(format!("could not purge {name}/{file}: {error}")))?;
    }
    fs::unlinkat(directory, name, AtFlags::REMOVEDIR)
        .map_err(|error| io::Error::other(format!("could not remove {name}: {error}")))
}

#[cfg(test)]
mod tests {
    use std::{fs, io, os::fd::AsFd};

    use super::{move_between, staging_directory};

    #[test]
    fn delete_staging_restores_subtitles_when_the_video_move_fails() {
        let root = tempfile::tempdir().expect("library");
        let source = fs::File::open(root.path()).expect("library descriptor");
        let (name, staging) = staging_directory(source.as_fd()).expect("stage");
        fs::write(root.path().join("Song.srt"), "captions").expect("subtitle");
        let moves = [
            ("Song.srt".to_owned(), "0".to_owned()),
            ("Song.mp4".to_owned(), "1".to_owned()),
        ];
        let error = move_between(source.as_fd(), staging.as_fd(), &moves)
            .expect_err("video disappeared before staging");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(
            fs::read_to_string(root.path().join("Song.srt")).expect("restored subtitle"),
            "captions"
        );
        assert_eq!(
            fs::read_dir(root.path().join(name))
                .expect("stage entries")
                .count(),
            0
        );
    }
}
