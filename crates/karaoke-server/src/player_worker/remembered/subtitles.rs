use std::{
    collections::BTreeMap,
    io::{self, BufRead as _, Cursor, Read as _, Write as _},
};

use karaoke_core::{LyricOffset, SongId, SubtitleChoice};
use karaoke_library::FileMediaStore;
use tokio::{runtime::Handle, sync::watch};
use tracing::warn;

use super::{SourceVersion, persistence::field};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum TrackIdentity {
    Embedded(u32),
    Local(SourceVersion),
}

type TrackOffsets = BTreeMap<(SongId, TrackIdentity), (SourceVersion, LyricOffset)>;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Choices {
    pub(crate) selected: BTreeMap<SongId, (SourceVersion, SubtitleChoice)>,
    pub(crate) local: BTreeMap<SongId, SourceVersion>,
    pub(crate) timing: TrackOffsets,
}

impl Choices {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn save_selection(
        &mut self,
        song: SongId,
        source: SourceVersion,
        choice: SubtitleChoice,
        local: Option<SourceVersion>,
    ) {
        if let Some(local) = local {
            self.local.insert(song.clone(), local);
        } else {
            self.local.remove(&song);
        }
        self.selected.insert(song, (source, choice));
    }

    pub(crate) fn remove_selection(&mut self, song: &SongId) {
        self.selected.remove(song);
        self.local.remove(song);
    }

    pub(crate) fn offset(
        &self,
        song: &SongId,
        source: SourceVersion,
        track: TrackIdentity,
    ) -> LyricOffset {
        self.timing
            .get(&(song.clone(), track))
            .filter(|(saved, _)| *saved == source)
            .map_or(LyricOffset::NEUTRAL, |(_, offset)| *offset)
    }

    pub(crate) fn save_offset(
        &mut self,
        song: SongId,
        source: SourceVersion,
        track: TrackIdentity,
        offset: LyricOffset,
    ) {
        if offset == LyricOffset::NEUTRAL {
            self.timing.remove(&(song, track));
        } else {
            self.timing.insert((song, track), (source, offset));
        }
    }

    pub(crate) fn migrate(&mut self, previous: &SongId, next: Option<&SongId>) {
        let selected = self.selected.remove(previous);
        let local = self.local.remove(previous);
        if let (Some(next), Some((source, choice))) = (next, selected) {
            self.save_selection(next.clone(), source, choice, local);
        }
        let mut moved = Vec::new();
        self.timing.retain(|(song, track), value| {
            if song == previous {
                moved.push((*track, *value));
                false
            } else {
                true
            }
        });
        if let Some(next) = next {
            self.timing.extend(
                moved
                    .into_iter()
                    .map(|(track, value)| ((next.clone(), track), value)),
            );
        }
    }
}

#[cfg(test)]
impl std::ops::Deref for Choices {
    type Target = BTreeMap<SongId, (SourceVersion, SubtitleChoice)>;
    fn deref(&self) -> &Self::Target {
        &self.selected
    }
}

#[cfg(test)]
impl<const N: usize> From<[(SongId, (SourceVersion, SubtitleChoice)); N]> for Choices {
    fn from(records: [(SongId, (SourceVersion, SubtitleChoice)); N]) -> Self {
        Self {
            selected: BTreeMap::from(records),
            ..Self::default()
        }
    }
}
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

fn write_source(bytes: &mut Vec<u8>, source: SourceVersion) -> io::Result<()> {
    write!(
        bytes,
        "{} {} {} {} {}",
        source.device, source.inode, source.length, source.modified, source.modified_ns
    )
}

fn read_source(fields: &mut std::str::SplitAsciiWhitespace<'_>) -> io::Result<SourceVersion> {
    Ok(SourceVersion {
        device: field(fields)?,
        inode: field(fields)?,
        length: field(fields)?,
        modified: field(fields)?,
        modified_ns: field(fields)?,
    })
}

fn encode(choices: &Choices) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for (song, (source, choice)) in &choices.selected {
        write_source(&mut bytes, *source)?;
        write!(bytes, " {} {}", choice.get(), song.as_str().len())?;
        if let Some(local) = choices.local.get(song) {
            bytes.write_all(b" ")?;
            write_source(&mut bytes, *local)?;
        }
        bytes.write_all(b"\n")?;
        bytes.write_all(song.as_str().as_bytes())?;
    }
    for ((song, track), (source, offset)) in &choices.timing {
        bytes.write_all(b"T ")?;
        write_source(&mut bytes, *source)?;
        write!(bytes, " {} {} ", offset.get(), song.as_str().len())?;
        match track {
            TrackIdentity::Embedded(id) => write!(bytes, "E {id}")?,
            TrackIdentity::Local(version) => {
                bytes.write_all(b"L ")?;
                write_source(&mut bytes, *version)?;
            }
        }
        bytes.write_all(b"\n")?;
        bytes.write_all(song.as_str().as_bytes())?;
    }
    Ok(bytes)
}

fn read_song(reader: &mut Cursor<&[u8]>, length: usize) -> io::Result<SongId> {
    if length > reader.get_ref().len() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut name = vec![0; length];
    reader.read_exact(&mut name)?;
    SongId::new(String::from_utf8(name).map_err(io::Error::other)?)
        .ok_or_else(|| io::ErrorKind::InvalidData.into())
}

fn decode(bytes: &[u8]) -> io::Result<Choices> {
    let mut reader = Cursor::new(bytes);
    let mut choices = Choices::new();
    let mut header = String::new();
    while reader.read_line(&mut header)? != 0 {
        if let Some(timing) = header.strip_prefix("T ") {
            decode_timing(&mut choices, &mut reader, timing)?;
        } else {
            let mut fields = header.split_ascii_whitespace();
            let source = read_source(&mut fields)?;
            let choice = SubtitleChoice::new(field(&mut fields)?);
            let length = field(&mut fields)?;
            let local = if fields.clone().next().is_some() {
                Some(read_source(&mut fields)?)
            } else {
                None
            };
            if fields.next().is_some() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let song = read_song(&mut reader, length)?;
            choices.save_selection(song, source, choice, local);
        }
        header.clear();
    }
    Ok(choices)
}

fn decode_timing(
    choices: &mut Choices,
    reader: &mut Cursor<&[u8]>,
    header: &str,
) -> io::Result<()> {
    let mut fields = header.split_ascii_whitespace();
    let source = read_source(&mut fields)?;
    let offset = LyricOffset::new(field(&mut fields)?).ok_or(io::ErrorKind::InvalidData)?;
    let length = field(&mut fields)?;
    let track = match fields.next() {
        Some("E") => TrackIdentity::Embedded(field(&mut fields)?),
        Some("L") => TrackIdentity::Local(read_source(&mut fields)?),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    };
    if fields.next().is_some() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    choices.save_offset(read_song(reader, length)?, source, track, offset);
    Ok(())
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

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn local_selection_and_track_specific_timing_round_trip() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source.mp4");
        std::fs::write(&path, b"source").unwrap();
        let version = SourceVersion::from(&std::fs::metadata(&path).unwrap());
        let lyric = root.path().join("source.lrc");
        std::fs::write(&lyric, b"lyrics").unwrap();
        let local = SourceVersion::from(&std::fs::metadata(&lyric).unwrap());
        let song = SongId::new("source.mp4".into()).unwrap();
        let mut choices = Choices::new();
        choices.save_selection(song.clone(), version, SubtitleChoice::new(2), Some(local));
        choices.save_offset(
            song.clone(),
            version,
            TrackIdentity::Local(local),
            LyricOffset::new(-150).unwrap(),
        );
        choices.save_offset(
            song.clone(),
            version,
            TrackIdentity::Embedded(1),
            LyricOffset::new(100).unwrap(),
        );
        let decoded = decode(&encode(&choices).unwrap()).unwrap();
        assert_eq!(decoded, choices);
        assert_eq!(decoded.local.get(&song), Some(&local));
        assert_eq!(
            decoded
                .offset(&song, version, TrackIdentity::Local(local))
                .get(),
            -150
        );
        assert_eq!(
            decoded
                .offset(&song, version, TrackIdentity::Embedded(1))
                .get(),
            100
        );
    }
}
