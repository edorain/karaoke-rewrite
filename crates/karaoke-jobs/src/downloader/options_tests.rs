use std::{fs, path::Path};

use crate::{DownloadOptions, DownloadQuality};

use super::{YtDlp, file_name};

#[test]
fn selected_download_options_map_to_fixed_formats_and_creator_caption_arguments() {
    let adapter = YtDlp {
        root: "unused".into(),
        binary: "yt-dlp".to_owned(),
    };
    for (quality, format) in [
        (DownloadQuality::Best, "best[ext=mp4]"),
        (DownloadQuality::UpTo360p, "best[ext=mp4][height<=360]"),
        (DownloadQuality::UpTo720p, "best[ext=mp4][height<=720]"),
    ] {
        for captions in [false, true] {
            let command = adapter.command(
                Path::new("payload.mp4"),
                Path::new("title"),
                "https://www.youtube.com/watch?v=abcdefghij0",
                DownloadOptions { quality, captions },
            );
            let args: Vec<_> = command.as_std().get_args().collect();
            assert!(args.windows(2).any(|pair| pair == ["--format", format]));
            assert_eq!(args.iter().any(|arg| *arg == "--embed-subs"), captions);
            assert_eq!(
                args.windows(2)
                    .any(|pair| pair == ["--sub-langs", "all,-live_chat"]),
                captions
            );
            assert!(!args.iter().any(|arg| *arg == "--write-auto-subs"));
        }
    }
}

#[test]
fn download_copy_names_are_unique_and_keep_the_legacy_default() {
    let dir = tempfile::tempdir().unwrap();
    let title = dir.path().join("title");
    fs::write(&title, "Chanson 🎶").unwrap();
    let mut names = std::collections::BTreeSet::new();
    for quality in [
        DownloadQuality::Best,
        DownloadQuality::UpTo360p,
        DownloadQuality::UpTo720p,
    ] {
        for captions in [false, true] {
            let name = file_name(&title, "abcdefghij0", DownloadOptions { quality, captions });
            assert!(names.insert(name));
        }
    }
    assert!(names.contains("Chanson 🎶 [abcdefghij0].mp4"));
}
