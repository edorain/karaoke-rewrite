# D10 · Server stack

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Use Tokio for the bounded actor and worker tasks and axum for HTTP and WebSocket endpoints. Keep the runtime outside core.

## Alternatives and consequences

A synchronous server with worker threads adds coordination work for WebSockets, cancellation and fan-out.

## Verification

UNVERIFIED acceptance check. Check bounded fan-out, shutdown and reconnect with real WebSocket clients and a virtual player. Register exact dependencies when introducing crates.
