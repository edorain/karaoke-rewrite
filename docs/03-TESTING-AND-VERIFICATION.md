# Testing and verification

The goal: you can tell the app is correct without asking a human. The test suite is the oracle. There is no old implementation to diff against, because the old app is buggy.

## Verification tiers
| Command | Contents | When |
|---|---|---|
| `just check-fast` | fmt check, clippy `-D warnings`, unit tests | inner loop, before every commit |
| `just check` | fast tier plus all tests (nextest and doctests), rustdoc `-D warnings`, `cargo deny`, `cargo machete`, protocol snapshots, JavaScript session tests, Python instrumental configuration tests and the Chromium page tests | before declaring anything done; CI on every push |
| `just check-slow` | `cargo llvm-cov` on core with threshold, `cargo mutants` on core, fuzz smoke runs, soak scenario | before closing a phase; nightly if CI allows |

The full check also requires Node.js, Python 3 and Docker Compose with GPU configuration support. The JavaScript tests use Node's built-in test runner. The Python checks use the standard library and validate Compose configuration locally without running containers or requiring a GPU.

The Chromium page tests (`just check-browser`) also need Chromium, mpv and FFmpeg. They start the native server with headless mpv and drive the guest and host pages over the DevTools pipe. Set `KARAOKE_CHROMIUM` to use a browser binary not named `chromium`.

## Test layers
1. **Unit tests** next to the code in `#[cfg(test)]` modules. Pure logic, no I/O.
2. **Property tests** (`proptest`) for the invariants I1 to I11 in docs/01-ARCHITECTURE.md. Generate random sequences of commands from random clients and roles, run them through `apply`, and assert the invariants after every step. Commit `proptest-regressions/` files.
3. **State machine tests**: the playback transition table in docs/SPEC.md is encoded as a test that tries every (state, event) pair and checks the result against the table.
4. **Protocol snapshot tests** (`insta`) for every wire message. Snapshot changes are reviewed deliberately.
5. **Scenario tests** using `karaoke-testkit`: in-process server, `FakePlayer`, fake `MediaStore`, fake downloader, virtual clock, real WebSocket test clients. These are the end-to-end tests.
6. **Fuzzing** (`cargo-fuzz`) for protocol message parsing and filename/title normalization.
7. **Hardware or platform smoke tests** against the real playback engine and a real TV. Marked `#[ignore]`, run manually, with a documented checklist in docs/manual-checks.md. Results are reported as VERIFIED only if you actually ran them.

## Required scenario tests (from the bugs we are designing out)
Name each test after the scenario. These must exist before the related feature is called done.
- Two clients behind the same IP join, queue, and each receives only the updates they should, tracked by token not address.
- One client opens a second tab, both stay in sync, closing one does not drop the other.
- A client disconnects mid-playback, reconnects with its token and last revision, and converges to the server state.
- Two phones edit the queue at the same instant (add, remove, reorder the same entry). Result is deterministic and both converge.
- Skip during Loading, skip during Playing, skip while Paused. No double advance.
- A stale `Ended` event from a skipped track is ignored (stale `PlayToken`).
- Player crashes mid-song: queue advances, error is logged and surfaced, no stuck state.
- Queue empties while playing the last song, then a new song is added while idle.
- Guest attempts every host-only command: all rejected, state unchanged, rejection reason correct. Host succeeds.
- A client sends a forged role or someone else's `entry_id` for removal: rejected.
- A LAN browser without valid credentials cannot join or read the catalog. A current invitation admits a new Guest; a previous session's credentials fail.
- An admitted participant opens LAN Host mode with the same identity, performs Host commands, and returns to Guest mode. Concurrent Host connections preserve queue ownership; Guest connections reject Host-only commands and cached receipts. Wrong Origin and unauthenticated TV access are rejected.
- Slow client: its outbound channel fills, it is dropped and resyncs, other clients and the actor are unaffected.
- Malformed, oversized, unknown-field, and wrong-version messages: rejected without crashing.
- Library with Unicode titles (CJK, accents, combining marks, emoji): preserved on display, findable by normalized search.
- Library scan with unreadable files, non-UTF-8 names, symlink loops, path traversal attempts: reported, never crashes, never escapes the root.
- (Phase 2) Download fails, times out, or is cancelled during playback: playback continues, no library entry is left behind, requester is told.
- (Phase 2) Duplicate download requests for the same video and settings: one job. Different settings produce separate jobs.

## Release checks as automated tests
Each phase release check in docs/00-PROJECT-BRIEF.md becomes a test named `release_check_phase1_*` etc. in `crates/karaoke-server/tests/`. A phase is done only when these pass in `just check`, plus the manual platform checklist is run by the human.

## Rules of engagement
- Write the failing test first, see it fail for the right reason, then implement.
- Never change an existing test to make it pass. If you believe the test is wrong, stop and ask. Test edits get a separate `test-change:` commit with a reason.
- No flaky tests. No sleeps. Use the virtual clock. Tests must be deterministic and seeded. A flaky test is a bug to fix now, not to retry.
- Prefer real components over mocks. Mock only the boundaries: player, downloader, media store, clock. Do not mock core.
- Assert on observable behavior (events, snapshots, rejections), not on internals.
- Coverage is a smell detector, not a goal. Core must stay above the threshold in the justfile, and mutation testing on core must have no surviving mutants in the queue, permissions, and playback modules without a written explanation.
- When you fix a bug, add the test that would have caught it first.

## What to report
In every task report: which tests are new, what each one proves, what remains UNVERIFIED, and for anything touching the real engine or TV, whether you actually ran it.
