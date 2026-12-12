#![no_main]

use std::path::Path;

use karaoke_core::SongId;
use karaoke_library::{Catalog, Song};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let Ok(path) = std::str::from_utf8(bytes) else {
        return;
    };
    let Some(id) = SongId::new(path.to_owned()) else {
        return;
    };
    assert_eq!(id.as_str(), path, "song ID preserves the filename bytes");
    let Some(title) = Path::new(path).file_stem().and_then(|stem| stem.to_str()) else {
        return;
    };
    let catalog = Catalog::new(vec![Song {
        id,
        title: title.to_owned(),
    }]);
    let song = catalog
        .search(title)
        .next()
        .expect("find a title by its own spelling");
    assert_eq!(
        song.title, title,
        "normalization preserves the display title"
    );
    assert_eq!(song.id.as_str(), path, "normalization preserves the path");
});
