use std::{
    collections::BTreeMap,
    io::{self, BufRead as _, Cursor, Read as _, Write as _},
};

use karaoke_core::{SongId, VideoOffset};
use karaoke_library::FileMediaStore;
use tokio::{runtime::Handle, sync::watch};
use tracing::warn;

use super::SourceVersion;

pub(crate) type Offsets = BTreeMap<SongId, (SourceVersion, VideoOffset)>;
pub(crate) type Persistence = (Offsets, watch::Sender<Offsets>);

pub(crate) fn load(store: &FileMediaStore) -> Offsets {
    match store.read_video_timing().and_then(|bytes| decode(&bytes)) {
        Ok(offsets) => offsets,
        Err(error) => {
            warn!(%error, "could not read saved video timing");
            Offsets::new()
        }
    }
}

pub(crate) fn run(store: &FileMediaStore, runtime: &Handle, mut updates: watch::Receiver<Offsets>) {
    // The actor owns the sender. Drain the latest update even after it closes on shutdown.
    while runtime.block_on(updates.changed()).is_ok() {
        let offsets = updates.borrow_and_update().clone();
        if let Err(error) = encode(&offsets).and_then(|bytes| store.write_video_timing(&bytes)) {
            warn!(%error, "could not save video timing");
        }
    }
}

fn encode(offsets: &Offsets) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for (song, (source, offset)) in offsets {
        writeln!(
            bytes,
            "{} {} {} {} {} {} {}",
            source.device,
            source.inode,
            source.length,
            source.modified,
            source.modified_ns,
            offset.get(),
            song.as_str().len()
        )?;
        bytes.write_all(song.as_str().as_bytes())?;
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> io::Result<Offsets> {
    let mut reader = Cursor::new(bytes);
    let mut offsets = Offsets::new();
    let mut header = String::new();
    while reader.read_line(&mut header)? != 0 {
        let mut fields = header.split_ascii_whitespace();
        let source = SourceVersion {
            device: field(&mut fields)?,
            inode: field(&mut fields)?,
            length: field(&mut fields)?,
            modified: field(&mut fields)?,
            modified_ns: field(&mut fields)?,
        };
        let offset = VideoOffset::new(field(&mut fields)?).ok_or(io::ErrorKind::InvalidData)?;
        let length: usize = field(&mut fields)?;
        if fields.next().is_some() || length > bytes.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut name = vec![0; length];
        reader.read_exact(&mut name)?;
        let song = SongId::new(String::from_utf8(name).map_err(io::Error::other)?)
            .ok_or(io::ErrorKind::InvalidData)?;
        if offset != VideoOffset::NEUTRAL {
            offsets.insert(song, (source, offset));
        }
        header.clear();
    }
    Ok(offsets)
}

pub(super) fn field<T: std::str::FromStr>(
    fields: &mut std::str::SplitAsciiWhitespace<'_>,
) -> io::Result<T> {
    fields
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_offsets_survive_reopening_and_preserve_unicode_and_newlines() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.mp4");
        std::fs::write(&source, b"source").unwrap();
        let version = SourceVersion::from(&std::fs::metadata(source).unwrap());
        let song = SongId::new("歌\n詞.mp4".into()).unwrap();
        let offsets = Offsets::from([(song, (version, VideoOffset::new(-150).unwrap()))]);
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        store
            .write_video_timing(&encode(&offsets).unwrap())
            .unwrap();
        let reopened = FileMediaStore::new(root.path().to_str().unwrap().into());
        assert_eq!(load(&reopened), offsets);
        reopened
            .write_video_timing(&encode(&Offsets::new()).unwrap())
            .unwrap();
        assert!(load(&reopened).is_empty());
        assert!(decode(b"invalid").is_err());
    }
}
