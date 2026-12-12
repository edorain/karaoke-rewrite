# D12 · Download tool

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Use external yt-dlp for Phase 2. Pin the initial evaluation release to 2026.12.06. Record the exact release and artifact digest in packaging, check the version before enabling jobs, and update only through a reviewed change.

## Alternatives and consequences

An unpinned executable can change behavior independently of the server. Embedding a downloader couples its update cycle to playback.

## Verification

UNVERIFIED acceptance check. Verify the artifact and run acquisition fixtures before shipping a pin. A missing tool or version mismatch disables downloads while local playback remains available.

VERIFIED locally: yt-dlp reported 2026.12.06. Downloads were not exercised. [Release record](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.06)
