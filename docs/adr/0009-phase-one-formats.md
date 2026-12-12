# D9 · Phase one formats

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Scan local MP4 files in Phase 1. Surface unsupported or corrupt streams as playback errors and continue the queue.

## Alternatives and consequences

Adding audio-only and CDG files expands both rendering and test scope.

## Verification

UNVERIFIED acceptance check. Scan mixed extensions and test a playable H.264/AAC MP4 and an unreadable or corrupt MP4.
