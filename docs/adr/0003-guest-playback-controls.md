# D3 · Guest playback controls

Status: Accepted · 2026-12-12 · User decision

## Decision

Grant guests skip, pause, resume, restart and volume for the shared player. Apply the same playback-state validation as for the host.

## Alternatives and consequences

Per-session toggles require more configuration and permission states.

## Verification

UNVERIFIED acceptance check. Test each control for both roles. Guests retain own-entry removal only. Reorder, clear, rescan and administration require Host.
