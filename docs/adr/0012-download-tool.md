# D12 · Download tool

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Use external yt-dlp for Phase 2. Pin the initial evaluation release to 2026.12.06. Record the exact release and artifact digest in packaging, check the version before enabling jobs, and update only through a reviewed change.

## Alternatives and consequences

An unpinned executable can change behavior independently of the server. Embedding a downloader couples its update cycle to playback.

## Verification

The server checks the version at startup before accepting jobs. A missing tool or version mismatch disables downloads while local playback remains available.

VERIFIED on 2026-12-14. A guest WebSocket downloaded a Creative Commons test video into the native library with the upstream 2026.12.06 executable. [Release record](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.06)

The upstream Unix artifact named `yt-dlp` for 2026.12.06 matched SHA-256 `72dc239eb5d7706361f166198753981d5353ef2d44672d0a5034a57ce595b26d`. Use that artifact for release packaging. The Docker build checks this digest before copying the executable into the runtime image. See the [Compose download check](../manual-checks.md#phase-2-compose-download-check) for runtime verification.
