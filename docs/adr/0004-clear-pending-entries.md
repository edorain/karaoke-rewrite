# D4 · Clear pending entries

Status: Accepted · 2026-12-12 · User decision

## Decision

Host clear removes all pending entries and preserves the current entry, playback state and play token. Retain the Phase 2 confirmation step.

## Alternatives and consequences

Stopping playback as part of clear would interrupt the current singer.

## Verification

UNVERIFIED acceptance check. Clear while loading, playing and paused. Assert no player stop and no pending entries. A subsequent natural end goes idle.
