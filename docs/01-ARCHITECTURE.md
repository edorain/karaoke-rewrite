# Architecture (binding requirements)

These are requirements, not suggestions. Deviating needs an ADR approved by the human (docs/adr/).

## 1. Layout and dependency direction
Cargo workspace, edition 2024.

```
crates/
  karaoke-core      pure domain: state, commands, events, permissions, queue, playback state machine
  karaoke-protocol  wire types (serde), protocol version, snapshot tests
  karaoke-library   scanning and search behind a MediaStore trait
  karaoke-player    Player trait, FakePlayer, real engine adapter (engine chosen by ADR)
  karaoke-jobs      Phase 2: job state machine, Downloader trait
  karaoke-server    axum + WebSocket, actor, config, composition root (the only binary)
  karaoke-testkit   fakes, virtual clock, scenario harness (dev-dependency only)
```

Dependencies point inward: `server -> {protocol, library, player, jobs} -> core`. `core` depends on nothing project-internal and on no async runtime. `testkit` is never a normal dependency.

## 2. Pure core
```
apply(state: &State, cmd: Command, ctx: &Ctx) -> Result<Applied, Rejection>
Applied { state: State, events: Vec<Event> }
```
- Deterministic: same state, command, and context give the same result.
- `Ctx` carries injected `now`, a monotonic id source, and a random source. The core never calls a clock or RNG itself.
- Rejected commands change nothing, including `revision`.
- Use immutable-style transitions or `&mut self` with a documented guarantee of no partial mutation on error. Property tests must prove it.
- Collections: `BTreeMap`/`BTreeSet`/`Vec` for deterministic order. `HashMap`/`HashSet` are disallowed in core (clippy config).

## 3. Single-writer actor
- One task owns `State`. It receives `Envelope { client, command_id, command }` from a bounded `mpsc` channel and publishes results.
- No `Arc<Mutex<State>>`. No locks held across `.await`.
- Each client connection has its own bounded outbound channel. If a client is too slow, drop it and let it resync with a snapshot. A slow client must never block the actor.
- Background work (library scan, downloads, player I/O) runs in separate tasks and reports back to the actor as commands (`LibraryUpdated`, `JobProgress`, `PlayerEvent`).
- Graceful shutdown via `CancellationToken`. Tasks spawned into a `JoinSet`. No detached `tokio::spawn`. The supervised local TV and authorized loopback Host HTTP exit route can request this lifecycle cancellation. The request is outside the session command stream and unavailable on the LAN listener.

## 4. Identity and roles
- A client is identified by an opaque, server-issued, random 128-bit token stored in the browser (not an IP, not a username).
- New LAN identities require the random invitation generated at server startup (ADR 0015). It is distinct from participant tokens and appears in the fragment of the private join URL. The actor validates participant tokens for protected LAN HTTP requests. Both credentials expire at restart. Local TV routes require the configured Host and loopback peer.
- One client may hold many connections (second tab, reconnect). Connections are tracked per connection id, clients per token.
- Roles: `Host`, `Guest`. A client cannot claim a role. Under D1, the LAN `/ws` endpoint grants Guest and `/host/ws` grants Host only after validating an existing participant token. New invited identities start as Guest on either endpoint. The dedicated loopback Host listener retains local Host access and serves the protected TV and development diagnostics. Existing local bookmarks remain valid. The actor stores the granted role per connection and checks it on every command, including retries.
- Display names are cosmetic and not unique.

## 5. Permissions
Every command is checked in `core` against the sender's role. The table below is the required shape. D3 grants guests the listed playback controls.

| Command | Host | Guest |
|---|---|---|
| AddToQueue (own request) | yes | yes |
| RemoveOwnEntry | yes | yes |
| RemoveAnyEntry | yes | no |
| Reorder | yes | no |
| Skip | yes | yes |
| Pause / Resume | yes | yes |
| Restart | yes | yes |
| Volume | yes | yes |
| SelectAudio (Phase 2) | yes | yes |
| Seek (Phase 3) | yes | no |
| SetPitch (Phase 3) | yes | yes |
| SetTempo (Phase 3) | yes | yes |
| SetVideoOffset (Phase 3) | yes | yes |
| SelectSubtitle (Phase 3) | yes | yes |
| SetLyricOffset (Phase 3) | yes | yes |
| FindLyrics / ChooseLyrics (Phase 3) | yes | yes |
| SetNormalization / SetNormalizationParameter / ResetNormalization (Phase 3) | yes | no |
| RenameSelf | yes | yes |
| SelectPicture | yes | yes |
| SetJoinQr | yes | yes |
| ClearQueue | yes | no |
| RescanLibrary | yes | no |
| RenameSong (Phase 2) | yes | no |
| DeleteSong (Phase 2) | yes | no |
| RequestDownload / RequestDownloadAndQueue (Phase 2) | yes | yes |
| CancelDownload (Phase 2) | yes | no |
| System/admin | yes | no |
| End session | local TV or loopback Host only | no |

Every row has a test for each role. Adding a command without adding its row and tests fails review.

## 6. Queue model and sync
- Queue entries have stable `EntryId`s. Commands refer to entries by id, never by index. This prevents races when two phones edit at once.
- Reorder is expressed as "move entry X after entry Y (or to front)", not "move index i to j".
- The state has a monotonically increasing `revision`. Each accepted state-changing command bumps it by exactly 1.
- Commands carry a client-generated `command_id`. The server treats repeats of the same `command_id` as idempotent (same outcome, no second state change). Keep a bounded dedupe window.
- Optional `expected_revision` on commands where staleness matters. A mismatch yields a `Rejection::Stale` that tells the client to resync.
- Allow duplicate entries (D2). Clear only pending entries and preserve current playback (D4).
- Downloading entries share the same pending order and permissions as ready entries. Select the first ready entry at playback advance and preserve every earlier downloading entry in place.

## 7. Wire protocol (WebSocket, JSON)
- Every message has `protocol_version`. Unknown fields in client messages are rejected (`deny_unknown_fields`). Maximum message size enforced. Origin checked on upgrade.
- Client to server: `Hello { token?, invitation?, last_revision? }`, `Command { command_id, expected_revision?, command }`, `Ping`.
- Server to client: `Welcome { client_id, role, token? }`, `Snapshot { revision, state }`, `Event { revision, events }`, `Accepted { command_id, revision }`, `Rejected { command_id, reason }`, `Pong`.
- Reconnect: client sends token and last revision. Server replies with a snapshot (simple, always correct). Event replay is an optimization for later.
- The protocol crate has snapshot tests (insta) for every message. Changing a snapshot is a deliberate, reviewed act.

## 8. Playback state machine
States: `Idle`, `Loading(entry)`, `Playing(entry)`, `Paused(entry)`. Errors are events that transition to the next entry (or `Idle`), not states you can get stuck in.
- Write the full transition table in docs/SPEC.md and encode it as an exhaustive `match` with no wildcard arm.
- Player events (`Ended`, `Error`, `Position`) re-enter through the same command path as `PlayerEvent`.
- Every `load` carries a `play_token` (generation counter). Player events with a stale token are ignored. This prevents the classic bug where an `Ended` event from a skipped track advances the queue a second time.
- Invariant: the current entry exists iff state is `Loading`, `Playing`, or `Paused`.

## 8b. Required invariants (each has a property test)
- I1 Entry ids are unique.
- I2 Rejected commands leave state and revision unchanged.
- I3 Accepted state-changing commands bump revision by exactly 1.
- I4 `apply` is deterministic.
- I5 Guests can never execute host-only commands.
- I6 Advancing never skips or repeats an entry.
- I7 Removing one entry never changes the relative order of the others.
- I8 Repeating a `command_id` never changes state a second time.
- I9 A client that reconnects and applies a snapshot holds exactly the server state.
- I10 Stale player events never affect state.
- I11 No sequence of valid commands reaches an invalid playback state.

## 9. Player abstraction
```
trait Player { load, play, pause, resume, seek, set_volume, stop }
```
- Capabilities are explicit (`PlayerCaps`) so Phase 3 features (pitch, tempo, audio delay, subtitle control) are optional capabilities, not afterthoughts.
- `FakePlayer` is deterministic and driven by the virtual clock. All scenario tests use it.
- The real engine is chosen by ADR after a time-boxed spike that proves it supports Phase 3 needs (see D5). Do not default to the old app's engine.
- The player runs in its own task. It never touches core state.

## 10. Library
- `MediaStore` trait over the filesystem. Scanning runs off the actor (`spawn_blocking` or a dedicated task) and reports `LibraryUpdated`.
- The library worker serializes scans, renames and deletes. The actor reserves the affected song IDs against queue additions until the worker reports completion, then publishes a successful edit before acknowledging the command.
- Stable `SongId` derived by an ADR-approved scheme (D6).
- Text: preserve original titles. Normalize (Unicode NFC, case-fold) only for search keys.
- Non-UTF-8 paths are rejected with a visible warning in the scan report. Use `camino`.
- Path handling must be traversal-safe. Never serve or open a path that is not inside the library root.

## 11. Jobs (Phase 2)
- A `Job` has an explicit state: `Pending`, `Running`, `Succeeded`, `Failed(reason)`, `Cancelled`. Transitions are tested.
- Downloader is behind a trait. The real one wraps an external tool at a pinned version. A fake downloader serves a tiny local file for tests.
- Download to a temp location, validate, then atomic rename into the library. A failed job never leaves a library entry.
- Failures are reported to the requester and logged with the job id. Playback is never affected.

## 12. Observability
- `tracing` everywhere, structured fields, no `println!`.
- Correlation fields on every span and event where applicable: `client_id`, `connection_id`, `command_id`, `entry_id`, `job_id`, `revision`.
- The actor logs every accepted and rejected command with its reason at `debug`/`info`.
- Dev-only `/debug/state` endpoint returning the current snapshot and a ring buffer of the last N events. Disabled in release by config.
- A bug report must be reproducible from the log plus the ring buffer.

## 13. Configuration
- One typed config struct, loaded once in the composition root, validated, fail fast with a clear error. File plus environment overrides.
- No `std::env::var` outside the config loader.

## 14. Security basics (LAN app, still do these)
- Validate and bound every input (lengths, counts, rates).
- Per-connection rate limiting on commands.
- Origin check on WebSocket upgrade.
- No path traversal. No shelling out with untrusted strings. Pass arguments as arrays, never via a shell.

## 15. Frontend
Thin client. It renders server state and sends intents. It holds no authority and no durable state. Technology decided by ADR (D7, local HTML and minimal JavaScript). If TypeScript is used: `strict`, no `any`, lint with the strictest sensible ruleset, and the protocol types generated from or checked against the Rust protocol crate.
