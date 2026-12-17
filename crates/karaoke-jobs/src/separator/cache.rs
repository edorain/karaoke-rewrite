use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read as _},
    os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

use rustix::fs::{FlockOperation, OFlags, flock};
use tempfile::{Builder, TempDir};

#[derive(Debug)]
pub(super) struct Cache {
    path: PathBuf,
    budget: u64,
    key: String,
    _temporary: Option<TempDir>,
    _lock: File,
}

impl Cache {
    pub(super) fn open(
        root: &Path,
        persistent: Option<(&Path, &str)>,
        budget: u64,
    ) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let (path, key, temporary) = if let Some((directory, key)) = persistent {
            if !(1..=64).contains(&key.len())
                || !key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid instrumental cache key",
                ));
            }
            let directory = directory.canonicalize()?;
            require_outside_library(&directory, &root)?;
            let path = directory.join("karaoke-instrumentals-v1");
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            (path, key.to_owned(), None)
        } else {
            let temp = Builder::new()
                .prefix("karaoke-instrumentals-")
                .permissions(fs::Permissions::from_mode(0o700))
                .tempdir()?;
            (
                temp.path().canonicalize()?,
                String::from("session"),
                Some(temp),
            )
        };
        require_outside_library(&path, &root)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "instrumental cache must be a private directory",
            ));
        }
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
            .open(path.join("lock"))?;
        flock(&lock, FlockOperation::NonBlockingLockExclusive)?;
        let cache = Self {
            path,
            budget,
            key,
            _temporary: temporary,
            _lock: lock,
        };
        cache.recover()?;
        Ok(cache)
    }

    fn recover(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if entry
                .file_name()
                .as_encoded_bytes()
                .starts_with(b"staging-")
                && entry.file_type()?.is_dir()
            {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }

    pub(super) fn stage(&self) -> io::Result<TempDir> {
        Builder::new().prefix("staging-").tempdir_in(&self.path)
    }

    pub(super) fn path(&self, source: &str) -> PathBuf {
        self.path.join(format!("{}-{source}.flac", self.key))
    }

    pub(super) fn reconcile(
        &self,
        expected: &BTreeSet<&PathBuf>,
    ) -> io::Result<(BTreeSet<PathBuf>, u64)> {
        let mut ready = BTreeSet::new();
        let mut used = 0_u64;
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "flac") {
                continue;
            }
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.is_file() && expected.contains(&path) && has_flac_header(&path)? {
                used = used.saturating_add(metadata.len());
                ready.insert(path);
            } else {
                fs::remove_file(&path)?;
            }
        }
        Ok((ready, self.budget.saturating_sub(used)))
    }
}

fn require_outside_library(path: &Path, root: &Path) -> io::Result<()> {
    if path.starts_with(root) {
        return Err(io::Error::other(
            "the instrumental cache must be outside the library",
        ));
    }
    Ok(())
}

fn has_flac_header(path: &Path) -> io::Result<bool> {
    let mut marker = [0; 4];
    match File::open(path)?.read_exact(&mut marker) {
        Ok(()) => Ok(&marker == b"fLaC"),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_cache_recovers_staging_enforces_budget_and_drops_retired_versions() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let cache = Cache::open(root.path(), Some((dir.path(), "model")), 12).unwrap();
        let kept = cache.path("current");
        let deleted = cache.path("deleted");
        let corrupt = cache.path("corrupt");
        fs::write(&kept, b"fLaC audio").unwrap();
        fs::write(&deleted, b"fLaC discarded").unwrap();
        fs::write(&corrupt, b"invalid").unwrap();
        let staging = cache.stage().unwrap().keep();
        fs::write(staging.join("partial"), b"incomplete").unwrap();
        assert!(Cache::open(root.path(), Some((dir.path(), "model")), 12).is_err());
        drop(cache);

        let cache = Cache::open(root.path(), Some((dir.path(), "model")), 12).unwrap();
        assert!(!staging.exists());
        let (ready, available) = cache.reconcile(&BTreeSet::from([&kept, &corrupt])).unwrap();
        assert_eq!(ready, BTreeSet::from([kept.clone()]));
        assert_eq!(available, 2);
        assert!(!deleted.exists());
        assert!(!corrupt.exists());
        drop(cache);

        let cache = Cache::open(root.path(), Some((dir.path(), "new_model")), 12).unwrap();
        let new = cache.path("current");
        assert_eq!(
            cache.reconcile(&BTreeSet::from([&new])).unwrap(),
            (BTreeSet::new(), 12)
        );
        assert!(!kept.exists());
    }
}
