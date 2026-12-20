# Design decisions

D1–D4 record the household policy. D5–D12 were selected under delegated authority. D13 records household download policy and the delegated operating rules. D14 records the approved shared pitch and tempo policy. D15 records the approved loudness normalization controls. Acceptance records design intent. Runtime behavior remains UNVERIFIED.

| ID | Accepted decision |
|---|---|
| D1 | [Local host authority](adr/0001-local-host-authority.md) — Grant Host authority only on a dedicated loopback listener. Check the accepted socket peer, allowed Host and browser Origin on each upgrade. The LAN listener always assigns Guest, even for a previously local token. |
| D2 | [Duplicate queue entries](adr/0002-duplicate-queue-entries.md) — Allow any singer to queue the same song repeatedly. Give each intentional add its own EntryId. |
| D3 | [Guest playback controls](adr/0003-guest-playback-controls.md) — Grant guests skip, pause, resume, restart and volume for the shared player. Apply the same playback-state validation as for the host. |
| D4 | [Clear pending entries](adr/0004-clear-pending-entries.md) — Host clear removes all pending entries and preserves the current entry, playback state and play token. Retain the Phase 2 confirmation step. |
| D5 | [Playback engine](adr/0005-playback-engine.md) — Use mpv as a supervised subprocess with private JSON IPC on Linux. Correlate engine load identifiers with PlayToken before handing observations to the actor. |
| D6 | [Library song identity](adr/0006-library-song-identity.md) — Use the validated UTF-8 path relative to the configured root as the stable SongId. Preserve filesystem spelling and case. Normalize only the search key. A rename produces a new ID. |
| D7 | [Phone frontend](adr/0007-phone-frontend.md) — Serve local HTML, CSS and a small vanilla JavaScript client from the Rust server. Render snapshots and send versioned intents over WebSocket. Bundle assets for offline use. |
| D8 | [First host platform](adr/0008-first-host-platform.md) — Target x86-64 Linux first, with an Arch-based Wayland desktop as the reference environment. |
| D9 | [Phase one formats](adr/0009-phase-one-formats.md) — Scan local MP4 files in Phase 1. Surface unsupported or corrupt streams as playback errors and continue the queue. |
| D10 | [Server stack](adr/0010-server-stack.md) — Use Tokio for the bounded actor and worker tasks and axum for HTTP and WebSocket endpoints. Keep the runtime outside core. |
| D11 | [Legacy code](adr/0011-legacy-code.md) — Build the rewrite from scratch. Use observed legacy behavior solely as input for product review. |
| D12 | [Download tool](adr/0012-download-tool.md) — Use external yt-dlp for Phase 2. Pin the initial evaluation release to 2026.12.06. Record the exact release and artifact digest in packaging, check the version before enabling jobs, and update only through a reviewed change. |
| D13 | [Download requests](SPEC.md#phase-2-first-slice-pasted-url-downloads) — Let guests and the host request downloads. Let the host cancel shared jobs. Bound work and report outcomes privately to each requester. Share requests for identical copies of a video. Keep separate copies for different settings and include creator captions when available and selected. See [download quality and captions](SPEC.md#phase-2-third-slice-download-quality-and-captions). |
| D14 | [Shared pitch and tempo](SPEC.md#phase-3-shared-pitch-and-tempo) — Both roles may adjust the current song, within ±6 semitones and 75–125% tempo, provided neutral settings bypass additional audio processing. Remembered settings must follow a successful host rename, be removed on deletion and invalidated on source replacement. |
| D15 | [Automatic loudness leveling](SPEC.md#phase-3-automatic-loudness-leveling) — Enable normalization by default. Only the host may toggle the shared normalization bypass, which lasts for the running session. Retain the shared volume control for guests and host. Use the approved smoothed loudness envelope targeting −18 LUFS, bounded to −12/+6 dB gain, with a −2 dBTP peak ceiling. |
