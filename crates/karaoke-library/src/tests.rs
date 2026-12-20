use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    io::{self, Read},
    os::unix::{
        ffi::OsStrExt,
        fs::{PermissionsExt, symlink},
    },
};

use camino::Utf8PathBuf;
use karaoke_core::{
    ClientId, Command, Ctx, DisplayName, EntryId, Event, PlaybackFailure, PlaybackObservation,
    Role, SongId, State, apply, apply_player_event, replace_catalog,
};

use crate::{Catalog, FileMediaStore, MediaStore, ScanWarningReason};

#[test]
fn rename_moves_unicode_media_and_matching_subtitles_in_the_same_folder() {
    let (root, store) = fixture();
    let album = root.path().join("Album");
    fs::create_dir(&album).expect("create album");
    for (name, bytes) in [
        ("Old.MP4", "video"),
        ("Old.srt", "captions"),
        ("Old.zh-Hant.vtt", "translated"),
        ("Old notes.srt", "other title"),
        ("Old.txt", "unrelated"),
    ] {
        fs::write(album.join(name), bytes).expect("write fixture");
    }
    let source = SongId::new("Album/Old.MP4".to_owned()).expect("source ID");
    let rename = crate::SongRename::new(source, "新しい曲".to_owned()).expect("valid rename");
    assert_eq!(rename.destination().as_str(), "Album/新しい曲.MP4");
    store
        .rename_song(&rename)
        .expect("rename media and subtitles");

    for (old, new, bytes) in [
        ("Old.MP4", "新しい曲.MP4", "video"),
        ("Old.srt", "新しい曲.srt", "captions"),
        ("Old.zh-Hant.vtt", "新しい曲.zh-Hant.vtt", "translated"),
    ] {
        assert!(!album.join(old).exists());
        assert_eq!(
            fs::read_to_string(album.join(new)).expect("renamed file"),
            bytes
        );
    }
    assert!(album.join("Old notes.srt").exists());
    assert!(album.join("Old.txt").exists());
}

#[test]
fn rename_refuses_collisions_and_substituted_paths_before_moving_any_file() {
    let (root, store) = fixture();
    let album = root.path().join("Album");
    fs::create_dir(&album).expect("create album");
    let source = SongId::new("Album/Old.mp4".to_owned()).expect("source ID");
    for title in ["../outside", "another/folder", "", ".", "\n", ".."] {
        assert!(crate::SongRename::new(source.clone(), title.to_owned()).is_none());
    }
    let rename = crate::SongRename::new(source, "New".to_owned()).expect("valid rename");
    fs::write(album.join("Old.mp4"), "original").expect("write media");
    fs::write(album.join("Old.srt"), "captions").expect("write companion");
    for name in ["New.mp4", "New.srt"] {
        let destination = album.join(name);
        fs::write(&destination, "existing").expect("create collision");
        assert_eq!(
            store.rename_song(&rename).expect_err("collision").kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            fs::read_to_string(&destination).expect("existing file"),
            "existing"
        );
        fs::remove_file(destination).expect("restore fixture");
        assert!(album.join("Old.mp4").exists());
        assert!(album.join("Old.srt").exists());
    }
    let outside = tempfile::tempdir().expect("outside directory");
    let outside_mp4 = outside.path().join("Old.mp4");
    fs::write(&outside_mp4, "outside").expect("write outside media");
    fs::remove_dir_all(&album).expect("remove fixture album");
    symlink(outside.path(), album).expect("substitute album with symlink");
    assert!(store.rename_song(&rename).is_err());
    assert_eq!(
        fs::read_to_string(outside_mp4).expect("outside unchanged"),
        "outside"
    );
    assert!(!outside.path().join("New.mp4").exists());
}

fn fixture() -> (tempfile::TempDir, FileMediaStore) {
    let directory = tempfile::tempdir().expect("create isolated library");
    let path = Utf8PathBuf::try_from(directory.path().to_path_buf()).expect("UTF-8 temporary root");
    (directory, FileMediaStore::new(path))
}

#[test]
fn downloaded_titles_are_clean_and_copy_ids_survive_scans() {
    let (root, store) = fixture();
    fs::create_dir(root.path().join("Album")).unwrap();
    let title = "夜の歌 [Live] 🎤";
    for suffix in ["", " cc", " 360p", " 360p cc", " 720p", " 720p cc"] {
        let path = format!("Album/{title} [E_ECT9D0Ydk{suffix}].MP4");
        fs::write(root.path().join(&path), b"media").unwrap();
    }
    for stem in [
        "Local [Live]",
        "Local [short]",
        "Local [E_ECT9D0Ydk 480p]",
        "Local [E_ECT9D0Ydk cc 720p]",
        "Local [E_ECT9D0Ydk] encore",
    ] {
        fs::write(root.path().join(format!("{stem}.mp4")), b"media").unwrap();
    }
    let catalog = Catalog::new(store.scan().unwrap().songs);
    let copies: Vec<_> = catalog.search(title).collect();
    assert_eq!(copies.len(), 6);
    assert!(copies.iter().all(|song| song.title == title));
    assert_eq!(
        copies
            .iter()
            .map(|song| &song.id)
            .collect::<BTreeSet<_>>()
            .len(),
        6
    );
    for song in catalog.search("Local") {
        assert_eq!(format!("{}.mp4", song.title), song.id.as_str());
    }
}

#[test]
fn renaming_download_preserves_source_suffix_and_companion_stem() {
    let (root, store) = fixture();
    let old = "Old [E_ECT9D0Ydk 720p cc]";
    let new = "新曲 [E_ECT9D0Ydk 720p cc]";
    for extension in ["mp4", "zh.srt"] {
        fs::write(root.path().join(format!("{old}.{extension}")), b"media").unwrap();
    }
    let source = SongId::new(format!("{old}.mp4")).unwrap();
    assert!(crate::SongRename::new(source.clone(), "a".repeat(251)).is_none());
    let rename = crate::SongRename::new(source, "新曲".into()).unwrap();
    assert_eq!(rename.destination().as_str(), format!("{new}.mp4"));
    store.rename_song(&rename).unwrap();
    assert!(root.path().join(format!("{new}.zh.srt")).exists());
    let report = store.scan().unwrap();
    assert_eq!(report.songs[0].title, "新曲");
    assert_eq!(report.songs[0].id, *rename.destination());
}

#[test]
fn mixed_mp4_extensions_and_unicode_titles_survive_scan_and_search() {
    let (root, store) = fixture();
    for folder in ["A", "B"] {
        fs::create_dir(root.path().join(folder)).expect("create nested directory");
    }
    let original = "Cafe\u{301} 夜の歌 🎤";
    for path in [
        format!("{original}.MP4"),
        "A/Straße.Mp4".to_owned(),
        "B/STRASSE.mp4".to_owned(),
        "ignore.mkv".to_owned(),
    ] {
        fs::write(root.path().join(path), b"fixture").expect("write media fixture");
    }

    let report = store.scan().expect("scan readable root");
    assert!(report.warnings.is_empty(), "these paths are readable");
    let catalog = Catalog::new(report.songs);
    assert_eq!(
        catalog.search("").count(),
        3,
        "only MP4 files are cataloged"
    );
    let song = catalog
        .search("CAFÉ 夜")
        .next()
        .expect("normalized substring match");
    assert_eq!(
        song.title, original,
        "display preserves combining marks and emoji"
    );
    assert_eq!(
        song.id.as_str(),
        format!("{original}.MP4"),
        "ID preserves filename spelling and extension"
    );
    assert_eq!(catalog.search("🎤").count(), 1, "emoji remain searchable");
    let ties: Vec<_> = catalog
        .search("STRASSE")
        .map(|song| song.id.as_str())
        .collect();
    assert_eq!(
        ties,
        ["A/Straße.Mp4", "B/STRASSE.mp4"],
        "full Unicode case folding ties, with exact path as tiebreaker"
    );
}

#[test]
fn chinese_titles_sort_by_pinyin_with_original_search_and_path_ties() {
    let (root, store) = fixture();
    for path in [
        "爱.mp4",
        "安.mp4",
        "岸.mp4",
        "Banana.mp4",
        "中國.mp4",
        "中国.mp4",
        "🎤.mp4",
    ] {
        fs::write(root.path().join(path), b"fixture").expect("write media fixture");
    }
    let catalog = Catalog::new(store.scan().expect("scan library").songs);
    let ascending: Vec<_> = catalog.search("").map(|song| song.title.as_str()).collect();
    assert_eq!(
        ascending,
        ["爱", "安", "岸", "Banana", "中国", "中國", "🎤"]
    );
    let descending: Vec<_> = catalog
        .search_descending("")
        .map(|song| song.title.as_str())
        .collect();
    assert_eq!(
        descending,
        ["🎤", "中国", "中國", "Banana", "安", "岸", "爱"]
    );
    assert_eq!(
        catalog
            .search("中国")
            .next()
            .expect("original title")
            .id
            .as_str(),
        "中国.mp4"
    );
    assert_eq!(catalog.search("zhong").count(), 0);
}

#[test]
fn non_utf8_paths_symlink_loops_and_outside_files_are_skipped() {
    let (root, store) = fixture();
    let outside = tempfile::tempdir().expect("create sibling directory");
    let external = outside.path().join("secret.mp4");
    fs::write(&external, b"outside").expect("write outside fixture");
    fs::write(
        root.path().join(OsStr::from_bytes(b"broken-\xff.mp4")),
        b"invalid path",
    )
    .expect("write non-UTF-8 file");
    symlink(root.path(), root.path().join("loop")).expect("create symlink loop");
    symlink(&external, root.path().join("escape.mp4")).expect("create external alias");

    let report = store
        .scan()
        .expect("invalid entries do not fail the root scan");
    assert!(
        report.songs.is_empty(),
        "none of the unsafe paths is cataloged"
    );
    let reasons: Vec<_> = report
        .warnings
        .iter()
        .map(|warning| warning.reason)
        .collect();
    assert_eq!(
        reasons,
        [
            ScanWarningReason::NonUtf8,
            ScanWarningReason::Symlink,
            ScanWarningReason::Symlink
        ],
        "all skipped paths are reported in order"
    );
    assert!(
        SongId::new("../secret.mp4".to_owned()).is_none(),
        "traversal has no valid SongId"
    );

    let escaped = SongId::new("escape.mp4".to_owned()).expect("lexical ID is valid");
    assert!(
        store.open_song(&escaped).is_err(),
        "opening an existing symlink is forbidden"
    );
}

#[test]
fn opening_a_catalog_entry_rechecks_its_ancestors_and_file() {
    let (root, store) = fixture();
    let outside = tempfile::tempdir().expect("create sibling directory");
    let folder = root.path().join("Album");
    fs::create_dir(&folder).expect("create album");
    fs::write(folder.join("original.mp4"), b"inside").expect("write valid fixture");
    fs::write(outside.path().join("original.mp4"), b"outside").expect("write replacement");
    let report = store.scan().expect("scan original directory");
    let song = report
        .songs
        .first()
        .expect("catalog includes original media");
    let mut contents = String::new();
    store
        .open_song(&song.id)
        .expect("valid path should open")
        .read_to_string(&mut contents)
        .expect("read fixture payload");
    assert_eq!(contents, "inside", "open returns the contained file");

    fs::remove_dir_all(&folder).expect("remove original folder");
    symlink(outside.path(), &folder).expect("replace folder with outside symlink");
    assert!(
        store.open_song(&song.id).is_err(),
        "open rechecks the replaced ancestor"
    );
}

#[test]
fn root_failure_is_distinct_from_an_unreadable_file() {
    let (root, store) = fixture();
    let denied = root.path().join("unreadable.mp4");
    fs::write(&denied, b"fixture").expect("write denied file");
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).expect("make unreadable");
    let report = store
        .scan()
        .expect("one unreadable file never invalidates the root");
    if fs::File::open(&denied).is_err() {
        assert!(report.songs.is_empty(), "unreadable media is omitted");
        assert_eq!(
            report.warnings.first().map(|warning| warning.reason),
            Some(ScanWarningReason::Unreadable(
                io::ErrorKind::PermissionDenied
            )),
            "read permission failure is reported"
        );
    }
    fs::remove_file(&denied).expect("fixture owner can remove it");
    fs::remove_dir(root.path()).expect("remove the configured root");
    assert_eq!(
        store
            .scan()
            .expect_err("missing root fails the scan")
            .kind(),
        io::ErrorKind::NotFound,
        "root errors are distinguishable from warnings"
    );
}

fn publish_scan(store: &FileMediaStore, state: &State) -> State {
    let titles = store
        .scan()
        .expect("scan fixture library")
        .songs
        .into_iter()
        .map(|song| (song.id, song.title))
        .collect();
    replace_catalog(state, titles)
        .expect("publish fixture catalog")
        .state
}

fn queue_fixture(root: &tempfile::TempDir, store: &FileMediaStore) -> State {
    let singer = ClientId::new(1);
    let initial = State::new(
        BTreeSet::new(),
        BTreeMap::from([(singer, DisplayName::new("Singer".to_owned()))]),
    );
    let sources = [(1, "first"), (2, "removed"), (3, "last")];
    for (_, name) in sources {
        fs::write(root.path().join(format!("{name}.mp4")), b"fixture").expect("write media");
    }
    let mut state = publish_scan(store, &initial);
    for (entry, name) in sources {
        let song = SongId::new(format!("{name}.mp4")).expect("valid ID");
        let context = Ctx {
            client: singer,
            role: Role::Guest,
            entry_id: Some(EntryId::new(entry)),
        };
        state = apply(&state, Command::AddToQueue(song), &context)
            .expect("enqueue")
            .state;
    }
    state
}

#[test]
fn a_removed_queued_source_can_report_an_error_and_advance() {
    let (root, store) = fixture();
    let mut state = queue_fixture(&root, &store);
    let first = state
        .current()
        .expect("first request is selected")
        .play_token;
    state = apply_player_event(&state, PlaybackObservation::Loaded(first))
        .expect("playing first request")
        .state;
    fs::remove_file(root.path().join("removed.mp4")).expect("remove the queued file");
    state = publish_scan(&store, &state);
    let loading = apply_player_event(&state, PlaybackObservation::Ended(first))
        .expect("advance to queued source")
        .state;
    let missing = loading.current().expect("missing source keeps its turn");
    assert_eq!(
        missing.entry.title, "removed",
        "queued metadata survives the rescan"
    );
    assert_eq!(
        store
            .open_song(&missing.entry.song)
            .expect_err("removed file cannot open")
            .kind(),
        io::ErrorKind::NotFound,
        "opening revalidates the source"
    );
    let recovered = apply_player_event(
        &loading,
        PlaybackObservation::Error {
            token: missing.play_token,
            reason: PlaybackFailure::SourceUnavailable,
        },
    )
    .expect("source error is applied");
    assert!(
        matches!(
            recovered.events.first(),
            Some(Event::PlaybackFailed {
                reason: PlaybackFailure::SourceUnavailable,
                ..
            })
        ),
        "the missing file is surfaced"
    );
    assert_eq!(
        recovered
            .state
            .current()
            .map(|current| current.entry.title.as_str()),
        Some("last"),
        "the next file is selected"
    );
}

mod delete;

#[test]
fn local_lyrics_follow_companion_ownership_and_survive_rename() {
    let (root, store) = fixture();
    let song = SongId::new("歌.mp4".into()).unwrap();
    for name in [
        "歌.mp4",
        "歌.srt",
        "歌.zh-Hant.lrc",
        "歌 notes.srt",
        "歌.en.mp4",
        "歌.en.srt",
    ] {
        fs::write(root.path().join(name), "fixture").unwrap();
    }
    symlink(root.path().join("歌.srt"), root.path().join("歌.fr.srt")).unwrap();
    let tracks = store.local_subtitles(&song).unwrap();
    let names: Vec<_> = tracks
        .into_iter()
        .filter_map(Result::ok)
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["歌.srt", "歌.zh-Hant.lrc"]);
    fs::remove_file(root.path().join("歌.fr.srt")).unwrap();
    fs::remove_file(root.path().join("歌.en.srt")).unwrap();
    let rename = crate::SongRename::new(song, "新曲".into()).unwrap();
    store.rename_song(&rename).unwrap();
    assert!(root.path().join("新曲.zh-Hant.lrc").is_file());
    store.delete_song(rename.destination()).unwrap();
    assert!(!root.path().join("新曲.zh-Hant.lrc").exists());
}
#[test]
fn retrieved_lyrics_survive_rename_but_not_source_replacement() {
    let root = tempfile::tempdir().unwrap();
    let store = FileMediaStore::new(root.path().to_str().unwrap().into());
    let song = SongId::new("Song.mp4".to_owned()).unwrap();
    fs::write(root.path().join("Song.mp4"), b"video").unwrap();
    let source = store.open_song(&song).unwrap().metadata().unwrap();
    store
        .install_lyrics(&song, &source, 42, "[00:01.00] line")
        .unwrap();
    assert_eq!(store.local_subtitles(&song).unwrap().len(), 1);
    let rename = crate::SongRename::new(song, "New".to_owned()).unwrap();
    store.rename_song(&rename).unwrap();
    assert_eq!(
        store.local_subtitles(rename.destination()).unwrap().len(),
        1
    );
    fs::write(root.path().join("New.mp4"), b"replacement video").unwrap();
    assert!(
        store
            .local_subtitles(rename.destination())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn retrieval_supports_a_maximum_length_song_name_and_deletes_the_private_cache() {
    let root = tempfile::tempdir().unwrap();
    let store = FileMediaStore::new(root.path().to_str().unwrap().into());
    let name = format!("{}.mp4", "a".repeat(251));
    let song = SongId::new(name.clone()).unwrap();
    fs::write(root.path().join(name), b"video").unwrap();
    let source = store.open_song(&song).unwrap().metadata().unwrap();
    store
        .install_lyrics(&song, &source, 42, "[00:01.00] line")
        .unwrap();
    assert_eq!(store.local_subtitles(&song).unwrap().len(), 1);
    let rename = crate::SongRename::new(song, "Short".to_owned()).unwrap();
    store.rename_song(&rename).unwrap();
    assert_eq!(
        store.local_subtitles(rename.destination()).unwrap().len(),
        1
    );
    let source = store
        .open_song(rename.destination())
        .unwrap()
        .metadata()
        .unwrap();
    store
        .install_lyrics(rename.destination(), &source, 43, "[00:02.00] second")
        .unwrap();
    let long = crate::SongRename::new(rename.destination().clone(), "a".repeat(251)).unwrap();
    store.rename_song(&long).unwrap();
    assert_eq!(store.local_subtitles(long.destination()).unwrap().len(), 2);
    store.delete_song(long.destination()).unwrap();
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
}
