use std::{
    collections::BTreeMap,
    io::{self, BufRead as _, Cursor, Read as _, Write as _},
};

use karaoke_core::{SongId, SubtitleChoice};
use karaoke_library::FileMediaStore;
use tokio::{runtime::Handle, sync::watch};
use tracing::warn;

use super::{SourceVersion, persistence::field};

pub(crate) type Choices = BTreeMap<SongId, (SourceVersion, SubtitleChoice)>;
pub(crate) type Persistence = (Choices, watch::Sender<Choices>);

pub(crate) fn load(store: &FileMediaStore) -> Choices {
    match store
        .read_subtitle_settings()
        .and_then(|bytes| decode(&bytes))
    {
        Ok(choices) => choices,
        Err(error) => {
            warn!(%error, "could not read saved subtitle selections");
            Choices::new()
        }
    }
}

pub(crate) fn run(store: &FileMediaStore, runtime: &Handle, mut updates: watch::Receiver<Choices>) {
    while runtime.block_on(updates.changed()).is_ok() {
        let choices = updates.borrow_and_update().clone();
        if let Err(error) = encode(&choices).and_then(|bytes| store.write_subtitle_settings(&bytes))
        {
            warn!(%error, "could not save subtitle selections");
        }
    }
}

fn encode(choices: &Choices) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for (song, (source, choice)) in choices {
        writeln!(
            bytes,
            "{} {} {} {} {} {} {}",
            source.device,
            source.inode,
            source.length,
            source.modified,
            source.modified_ns,
            choice.get(),
            song.as_str().len()
        )?;
        bytes.write_all(song.as_str().as_bytes())?;
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> io::Result<Choices> {
    let mut reader = Cursor::new(bytes);
    let mut choices = Choices::new();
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
        let choice = SubtitleChoice::new(field(&mut fields)?);
        let length: usize = field(&mut fields)?;
        if fields.next().is_some() || length > bytes.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut name = vec![0; length];
        reader.read_exact(&mut name)?;
        let song = SongId::new(String::from_utf8(name).map_err(io::Error::other)?)
            .ok_or(io::ErrorKind::InvalidData)?;
        choices.insert(song, (source, choice));
        header.clear();
    }
    Ok(choices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_off_and_track_choices_across_reopening() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source.mp4");
        std::fs::write(&path, b"source").unwrap();
        let version = SourceVersion::from(&std::fs::metadata(path).unwrap());
        let choices = Choices::from([
            (
                SongId::new("歌\n詞.mp4".into()).unwrap(),
                (version, SubtitleChoice::new(2)),
            ),
            (
                SongId::new("off.mp4".into()).unwrap(),
                (version, SubtitleChoice::new(0)),
            ),
        ]);
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        store
            .write_subtitle_settings(&encode(&choices).unwrap())
            .unwrap();
        assert_eq!(load(&store), choices);
        assert!(decode(b"invalid").is_err());
    }
}
