# Lyrics failure scenarios

Original discussion and acceptance checklist for the two approved backlog priorities, retained as a record of the design review. The approved requirements are [SUB01–SUB05](SPEC.md#phase-3-shared-subtitle-selection) and [LYR01–LYR05](SPEC.md#phase-3-synchronized-lyric-retrieval). Implementation and verification are recorded in [STATUS.md](STATUS.md#lyrics-backlog-approved-2026-12-20), alongside the [feasibility study](STATUS.md#lyrics-preparation-feasibility-2026-12-20). The proposals in the tables predate implementation.

## What the singer sees

| Situation | Proposed path | Coverage |
| --- | --- | --- |
| Clear lyrics are baked into the video | Keep the original picture and allow subtitles Off. | Existing selector supports Off for loaded tracks. Baked-in lyrics are always part of the picture. |
| Embedded lyrics are too small, low contrast or difficult to read | Select the track and render text at a consistent, readable TV size with sufficient contrast. | Priority 1. Actual TV readability needs verification. |
| Baked-in lyrics are too small or blurred | Use a suitable embedded, local or retrieved lyric track. Overlay on a sufficiently opaque background if the existing text interferes. | Priorities 1 and 2 when a suitable timed source exists. Covering all baked-in text may require a separate TV display decision. |
| Video has no lyrics and usable local timed lyrics exist | Discover and load the local track, then offer it in the shared selector. | Priority 1. The player currently starts with `--sub-auto=no`, so explicit sidecar discovery and loading are needed. |
| No embedded or local lyrics exist and the provider has a suitable synchronized track | Find lyrics, select the matching candidate, save it locally and offer it in the shared selector. | Priority 2. The action must remain available when the subtitle track list is empty. |
| Embedded captions are a translation, dialogue or auto-caption errors | Offer source and language labels, allow switching or turning subtitles Off, and make Find lyrics available even with tracks present. | Existing selection plus priorities 1 and 2. Study found an English translation tagged as Chinese. Labels alone cannot establish lyric quality. |
| Search returns several recordings or languages | Show useful artist, title, duration, album/version and language information where available. Ask the requester to select an ambiguous match. | Priority 2. The actual recording may differ despite similar duration. Automatic matching and selection policy needs review. |
| The correct lyric text is consistently early or late | Allow a lyric-only Earlier/Later/Reset adjustment, remembered for this song and lyric source. | Gap. Existing video timing adjusts the video relative to audio. Recommend reviewing a distinct subtitle timing control as part of these priorities. |
| Lyrics start correctly but drift, repeat the wrong chorus, omit verses or come from another arrangement | Try a different candidate or select another local track. | Partial. Realigning lyrics to this recording is future AI/acoustic alignment work. A constant timing adjustment cannot repair changing offsets or wrong lyrics. |
| Provider has only plain text or no result, and no usable timed track is available | Show the outcome and allow playback using the original video. A local timed lyric file can be supplied later. | Partial. Creating synchronized lyrics from plain text or audio is outside the two approved priorities. OCR remains deferred. |
| Video is instrumental-only | Use an existing lyric track or candidate with matching arrangement and timeline. | Covered when synchronized lyrics already match. Other arrangements need acoustic alignment or manual timing work. |
| Lyrics overlap the QR, video credits or another overlay | Review legibility and placement on the TV, including QR enabled, dark and bright video, long lines and Unicode text. | Priority 1 rendering acceptance. A full-screen lyrics-only mode is a separate possible improvement. |

## Reliability and lifecycle acceptance checklist

| Failure | Proposed acceptance check |
| --- | --- |
| Provider unreachable, timeout, rate limit, empty result or malformed response | Bounded background request, visible outcome and retry. Playback and queue remain usable. Cached lyrics work offline across restart. |
| Local or retrieved lyrics are malformed, empty, oversized, unsupported or outside the library root | Validate and bound the content before loading or installing. Reject an unusable file without affecting the media entry or previous selection. Check Unicode, multi-line cues, cue ordering and encoding. |
| A lyric request completes after skip, restart, song replacement or deletion | Verify song/source identity before cache installation and play token before applying it to the player. A result for an earlier play must never appear on a different song. |
| Two people retrieve or select lyrics at once, or a request is repeated after reconnect | Share identical retrieval work, serialize changes through the actor, confirm the current player selection and publish consistent state. Confirm retrieval authority in the spec. |
| A track disappears, is replaced, or track IDs change when new tracks are added | Remember stable source/track identity; test restoring the intended track after sidecar additions, removals and reorderings as well as explicit Off. Existing restoration checks the available numeric track ID and video source version, which is insufficient to distinguish changed tracks that reuse an ID. |
| Rename, delete, replacement, failed write or interrupted process | Use the existing companion-file lifecycle and atomic cache installation. Avoid overwriting user-supplied subtitles. Preserve the prior usable result when a retry fails. |
| Newly loaded track cannot be enabled, or player rejects a selection | Keep the confirmed prior track/Off, report failure to requester, and continue playback. Test addition while playing and paused, alongside seek, tempo, instrumental switching and reconnect. |

## Decisions raised during the review

- Whether Find lyrics runs on request or automatically when no usable lyrics are available, and whether guests can retrieve shared lyrics.
- Whether an unambiguous match should become selected automatically or be offered for explicit selection, including honoring a saved Off choice.
- Whether a simple lyric-only timing adjustment is included in the first implementation, and the desired TV subtitle style for readability and overlapping baked-in lyrics.

The approved decisions D19 and D20 specify manual lookup by either role, explicit candidate selection with confirmed activation even when the previous choice was Off, remembered per-track timing, and large high-contrast text subtitles. A separate lyrics-only display and covering baked-in lyrics remain possible future work. Physical TV readability and real-recording timing remain UNVERIFIED.
