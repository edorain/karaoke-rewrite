use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;

use crate::Song;

/// A searchable catalog ordered by normalized title and exact relative path.
#[derive(Debug, Default)]
pub struct Catalog {
    entries: Vec<IndexedSong>,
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
        Self { entries }
    }

    /// Finds normalized title substrings in catalog order. An empty query browses the catalog.
    pub fn search(&self, text: &str) -> impl Iterator<Item = &Song> {
        let query = search_key(text);
        self.entries
            .iter()
            .filter(move |entry| entry.key.contains(&query))
            .map(|entry| &entry.song)
    }
}

fn search_key(text: &str) -> String {
    // Start with canonical decomposition so case folding handles combining
    // characters consistently, then compose both operands into NFC.
    text.nfd().default_case_fold().nfc().collect()
}
