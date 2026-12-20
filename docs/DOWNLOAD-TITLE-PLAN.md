# Download identity and display titles

The first slice is implemented following the human's approval of the approach. See [verification status](STATUS.md#download-filename-review-2026-12-20) for automated and Chromium results. The duplicate-title presentation remains proposed.

## Goal

Keep the download's YouTube identifier and selected options in its filename. Show the human-readable song title throughout karaoke browsing and playback, including the default query for synchronized lyrics.

For example, `Bohemian Rhapsody [E_ECT9D0Ydk 720p cc].mp4` represents these separate properties:

| Property | Value |
| --- | --- |
| Display title | Bohemian Rhapsody |
| Source video ID | `E_ECT9D0Ydk` |
| Requested quality | Up to 720p |
| Creator captions requested | Yes |
| SongId | The complete path relative to the library root |

The source video ID identifies a YouTube video. The SongId identifies a particular library copy under [D6](adr/0006-library-song-identity.md). The quality and captions values describe the request, since actual resolution and available captions can differ.

## Recommended first slice

1. Interpret the existing downloader filename as structured source metadata at the library boundary. Recognize only its final suffix, including a valid 11-character YouTube ID, optional `360p` or `720p`, and optional `cc`, in the exact order the downloader writes them. Require a nonempty title before the suffix. Preserve Unicode and all other brackets in the title.
2. Use a single title-resolution function for startup scanning, manual rescans and immediate publication of downloaded songs. Extract only the basename from a nested path. The existing catalog title field carries the clean title to the server, phone pages, queue and TV, and supplies the default lyrics query.
3. Keep filename-based collision protection and the current download copy naming tests. Existing files remain in place and acquire their clean catalog titles on the next scan. Ordinary local filenames retain their original stems, except for a final suffix that exactly matches the download convention.
4. Preserve the existing suffix when the host renames a recognized download. The rename dialog edits the human-readable title. Validate the full resulting filename against the existing limits, and retain the current collision, queue reservation, companion-file and remembered-setting migration behavior. Deletion and subtitle discovery continue to use the full filename and its path-based identity.

The first slice can use the filename as durable source metadata and the existing catalog's separate title field. It requires no database or separate metadata file. A local filename that happens to end in exactly the downloader's convention is indistinguishable from an existing download. If strict provenance is required, explicit persistent metadata will be necessary.

## Follow-up for duplicate titles

Different source videos and quality/caption copies can share a display title. Give them a concise distinguishing detail in the library when their titles would otherwise be identical. Proposed details are the requested quality, caption preference and, when needed, source video ID. Decide the presentation before implementing this follow-up, since it may require additional catalog fields in the wire protocol.

## Alternative storage design

Explicit per-file metadata would allow the original provider title, user-edited title, video identity and request options to be recorded independently of the filename. A private companion file would need source-version validation, coordinated install, rename and delete, restart recovery, and a migration policy for existing downloads. Metadata embedded in MP4 would require reliable tag writing and bounded metadata extraction during scanning. Either design would still need a decision about existing filenames with ambiguous provenance.

Use explicit metadata if there is a requirement for provenance across arbitrary external renames, full provider titles beyond filename limits, or a richer media catalog. The current filename convention is adequate for the first display-title slice if the human accepts its legacy ambiguity.

## Acceptance checks

- Exercise all six download quality/caption combinations, Unicode titles, natural brackets, nested folders, mixed-case extensions, malformed suffixes and an ordinary local filename.
- Verify immediate Download and Queue publication, startup and manual rescan, guest and host library search, queue, Now Playing, Up Next, TV and the default lyrics query. The same title must appear throughout.
- Keep two videos with the same title and all settings variants independently queueable by SongId. Preserve no-overwrite behavior and shared jobs for matching requests.
- Rename a recognized download, rescan, restart and check the suffix, display title, subtitle companions and remembered playback settings. Cover collisions, length limits, and rejection while current or pending. Verify ordinary local renames as well.
- Run the relevant filesystem, downloader, actor and browser regressions, then `just check`.

## Decisions requested

The title-resolution slice uses the strict existing filename convention, including its ambiguity for matching local filenames, and preserves the suffix during host rename. The human approved the revised browser assertions, and the full browser regression passed. The duplicate-title presentation remains for review.
