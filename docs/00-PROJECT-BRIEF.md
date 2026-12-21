# Project brief

## Goal
A self-hosted home karaoke system. A host machine plays karaoke videos on a directly connected TV. Guests join from phone browsers on the local network, search the library, queue songs, and watch a shared queue.

## Why a rewrite
The inspiration project (OpenHomeKaraoke, Python, a descendant of PiKaraoke) is hard to debug. Known root causes found in review, all of which must be designed out here:
- WebSocket clients tracked by IP address, so clients behind one address interfere with each other.
- Admin actions without server-side permission checks.
- Queue and playback state spread across components, with no single source of truth.
- Heavy optional features (ML vocal separation, speech recognition, YouTube download) entangled with the core loop.

## What we are building (and how it differs)
A correct, observable core first. Fancy features are optional modules behind interfaces and arrive only after the core loop is solid.

## Clean-room stance
Use the old app for feature ideas and observed behavior only. Do not copy or translate code. Its feature inventory lives at `docs/reference/openhomekaraoke-inventory.md`. Treat that file as UNVERIFIED hypotheses about the old app, not as a spec. The spec for this project is docs/SPEC.md (you will draft it, the human approves it).

## Phases
Each phase ends with its release check passing as automated scenario tests.

### Phase 1 (MVP 1): run a karaoke night from a local library
- One host platform, one playback engine, one directly connected TV.
- Fullscreen idle and between-song display with join QR code, scan instructions, next song and singer. The full join link remains available on the local TV page and in the startup terminal.
- Scan a configurable song folder, manual rescan, browse and search, Unicode titles preserved. First format: MP4 only. Other formats come later.
- Guests join by phone on the local network, get an editable default display name, and queued songs are attributed to them.
- Shared queue: Now Playing, Up Next, full queue with singer names. Advance automatically. Host can reorder (up/down) and remove.
- Playback: pause/resume, skip, restart, volume. Guest permissions enforced on the server.
- Works with Wi-Fi but no internet.
- Release check: cold-start the host offline. Two guests join via QR, queue songs, and see the same order. A second tab and a reconnecting client stay in sync during playback. Host reorder and skip work, guest permissions hold, playback advances through the queue.

### Phase 2 (MVP 2): find and add songs during the session
- YouTube search and pasted URLs, background downloads with per-requester outcome, quality and subtitle options, library management (sort, filter, pagination, rename/delete handling companion files), drag-and-drop reorder, clear with confirmation.
- Guests and the host can request downloads. The host can cancel a download for the session.
- Add [one-click download and queue, with visible download feedback](SPEC.md#phase-2-download-and-queue-follow-ups). Put the song in the karaoke queue when the request is accepted, show when it is ready to play, and make failures easy to see and act on.
- Downloader is an external tool behind an interface. Failures never disrupt playback and never leave a broken library entry.
- Vocal separation for local songs, with an instrumental audio option for shared playback.

### Phase 3: improve singing and compatibility
- Seek, pitch (semitones), tempo, volume normalization, subtitle controls, remembered per-song timing, more media formats (MKV, AVI, WebM, MOV, MP3, M4A, MP3+CDG, zipped CDG), localization and transliterated sorting.
- Let users adjust audio/video sync while a song is playing by making the video appear earlier or later relative to the audio.
- Improve lyric readability by supporting existing embedded and local timed lyric tracks, then retrieving synchronized lyrics online for songs that need them.

### Later workstreams (decide by deployment need)
Browser TV playback, other host platforms (Linux, Windows, macOS, Raspberry Pi), host ops (stats, restart). The local TV session exit is supported.

## Non-goals (until the human says otherwise)
Voice input (dictation and voice queueing), scoring, saved playlists, favorites, performance recording, accounts and cloud sync, session persistence across host restarts (design so state is serializable, but do not build restore yet).

## Success criteria
- A bug report can be diagnosed from logs alone.
- Any queue or playback bug can be reproduced as a deterministic scenario test.
- `just check` is green at every commit on main.
