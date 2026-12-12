# D7 · Phone frontend

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Serve local HTML, CSS and a small vanilla JavaScript client from the Rust server. Render snapshots and send versioned intents over WebSocket. Bundle assets for offline use.

## Alternatives and consequences

A strict TypeScript SPA gives compile-time checks but requires a build step.

## Verification

VERIFIED. The server serves embedded assets and the local JavaScript tests exercise revision batches, saved-session reconnect and invalid-token recovery with mocked sockets.

UNVERIFIED acceptance check. Exercise two tabs and reconnect through the running server. Revisit if client state or protocol complexity justifies generated types.
