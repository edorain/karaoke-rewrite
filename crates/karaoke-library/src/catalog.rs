use std::collections::BTreeSet;

use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;

use crate::Song;

/// A searchable catalog ordered by normalized title and exact relative path.
#[derive(Debug, Default)]
pub struct Catalog {
    entries: Vec<IndexedSong>,
    folders: Vec<String>,
}

#[derive(Debug)]
struct IndexedSong {
    key: String,
    song: Song,
}

impl Catalog {
    /// Builds search keys without changing the display titles or song identities.
    #[must_use]
    pub fn new(songs: Vec<Song>) -> Self {
        let folders = songs
            .iter()
            .map(Song::folder)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let mut entries: Vec<_> = songs
            .into_iter()
            .map(|song| IndexedSong {
                key: search_key(&song.title),
                song,
            })
            .collect();
        entries.sort_unstable_by(|left, right| {
            (&left.key, &left.song.id).cmp(&(&right.key, &right.song.id))
        });
        Self { entries, folders }
    }

    /// Finds normalized title substrings in catalog order. An empty query browses the catalog.
    pub fn search(&self, text: &str) -> impl Iterator<Item = &Song> {
        matching(self.entries.iter(), text)
    }

    /// Finds normalized title substrings in descending title order, with ties in exact path order.
    pub fn search_descending(&self, text: &str) -> impl Iterator<Item = &Song> {
        let entries = self
            .entries
            .chunk_by(|left, right| left.key == right.key)
            .rev()
            .flatten();
        matching(entries, text)
    }

    /// Returns the catalogued parent folders, including an empty path for root songs.
    #[must_use]
    pub fn folders(&self) -> &[String] {
        &self.folders
    }
}

fn matching<'a>(
    entries: impl Iterator<Item = &'a IndexedSong>,
    text: &str,
) -> impl Iterator<Item = &'a Song> {
    let query = search_key(text);
    entries
        .filter(move |entry| entry.key.contains(&query))
        .map(|entry| &entry.song)
}

fn search_key(text: &str) -> String {
    // Start with canonical decomposition so case folding handles combining
    // characters consistently, then compose both operands into NFC.
    text.nfd().default_case_fold().nfc().collect()
}
