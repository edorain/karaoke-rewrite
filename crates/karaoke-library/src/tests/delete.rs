use std::{fs, io, os::unix::fs::symlink};

use karaoke_core::SongId;

use super::fixture;

#[test]
fn delete_removes_the_video_and_only_its_owned_subtitles() {
    let (root, store) = fixture();
    let folder = root.path().join("Album");
    fs::create_dir(&folder).expect("album");
    for name in [
        "歌.MP4",
        "歌.SRT",
        "歌.zh-Hant.vtt",
        "歌.notes.srt",
        "別.mp4",
    ] {
        fs::write(folder.join(name), name).expect("fixture file");
    }
    fs::write(root.path().join("歌.srt"), "other folder").expect("unrelated subtitle");

    store
        .delete_song(&SongId::new("Album/歌.MP4".to_owned()).expect("id"))
        .expect("delete the song");
    let mut names: Vec<_> = fs::read_dir(folder)
        .expect("list album")
        .map(|entry| entry.expect("album entry").file_name())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["別.mp4", "歌.notes.srt"]);
    assert!(root.path().join("歌.srt").is_file());
}

#[test]
fn delete_rejects_ambiguous_and_symlinked_companions_before_moving_any_file() {
    let (root, store) = fixture();
    let id = SongId::new("Song.mp4".to_owned()).expect("id");
    for name in ["Song.mp4", "Song.en.mp4", "Song.en.srt", "Song.ssa"] {
        fs::write(root.path().join(name), name).expect("fixture file");
    }
    assert_eq!(
        store
            .delete_song(&id)
            .expect_err("ambiguous subtitle")
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    fs::remove_file(root.path().join("Song.en.mp4")).expect("remove competing video");
    let outside = tempfile::tempdir().expect("outside library");
    let outside_file = outside.path().join("captions");
    fs::write(&outside_file, "untouched").expect("write outside file");
    symlink(&outside_file, root.path().join("Song.vtt")).expect("symlink");

    assert!(store.delete_song(&id).is_err());
    for name in ["Song.mp4", "Song.en.srt", "Song.ssa"] {
        assert_eq!(
            fs::read_to_string(root.path().join(name)).expect("preserved file"),
            name
        );
    }
    assert_eq!(
        fs::read_to_string(outside_file).expect("outside file"),
        "untouched"
    );
}
