# Coding standards (strict)

Tooling enforces what it can. These rules cover the rest. If a rule conflicts with a lint, the lint wins until a human changes it.

## Toolchain
- Rust edition 2024, stable toolchain pinned in `rust-toolchain.toml`. Record the pinned version in an ADR when you set up the skeleton.
- `cargo fmt` with the committed `rustfmt.toml`. Stable options only.
- Lints are configured once in the workspace `Cargo.toml` (`[workspace.lints]`). Every crate has `[lints] workspace = true`.
- Lint levels: rustc and clippy `all`, `pedantic`, `nursery`, `cargo` at deny, plus a curated set of `restriction` lints (see Cargo.toml). CI runs clippy with `-D warnings`.

## Hard bans
- `unsafe` (forbidden at workspace level).
- `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `unreachable!`, `dbg!`, `println!`, `eprintln!`. Tests may use `unwrap`, `expect`, `panic`, and indexing.
- `#[allow(...)]`. Use `#[expect(lint, reason = "...")]` only at the narrowest scope. Each one is reviewed.
- `as` numeric casts. Use `From`, `TryFrom`, or named conversion helpers.
- Slice or array indexing and string slicing. Use `get`, iterators, `split_at_checked`, etc.
- Unchecked arithmetic where overflow is possible. Use checked, saturating, or explicitly wrapping operations with a comment saying why.
- `HashMap`/`HashSet` in `karaoke-core` (nondeterministic order).
- Glob imports (except in test modules and preludes you define), and wildcard `_ =>` arms when matching on your own enums.
- Global mutable state, `lazy_static`-style singletons, `static mut`.
- `std::process::exit`, `std::thread::sleep`, direct `SystemTime::now`/`Instant::now`, direct `std::env::var` (inject or confine to the one approved place).

## Errors
- Libraries: typed errors with `thiserror`. One error enum per crate or module boundary, with actionable messages. No `Box<dyn Error>` in public APIs.
- `anyhow` (or equivalent) only in the server's `main` for top-level reporting.
- Never discard a `Result` (`let _ =` on a `Result` is denied). Handle it, propagate it, or log it with a reason.
- User-facing rejection reasons are a dedicated enum (`Rejection`), not strings.
- Add context at boundaries (which file, which job, which client), not at every layer.

## Types and design
- Make illegal states unrepresentable. Prefer enums with data over structs with flags and `Option`s that must be set together.
- Newtypes for every identifier and unit: `ClientId`, `ConnectionId`, `EntryId`, `SongId`, `JobId`, `Revision`, `PlayToken`, `Volume`, `Semitones`. No bare `u64` or `String` for domain concepts.
- No boolean parameters. Use two-variant enums. (`clippy.toml` sets `max-fn-params-bools = 1`.)
- Constructors validate. Fields are private unless a type is plain data.
- Exhaustive matching. Adding an enum variant should break compilation everywhere it matters.
- Prefer composition and plain functions. A trait is justified only at a boundary named in docs/01-ARCHITECTURE.md or when there are two real implementations (a test fake counts).
- No speculative generics, no builder for a type with fewer than 4 optional fields, no macro unless it removes 20+ lines of real duplication.
- Do not clone to dodge the borrow checker. If a clone is needed, say why in a short comment.
- Prefer `&str`, slices, and borrowing in function parameters. Return owned values when ownership transfers.
- `#[must_use]` on functions returning values that should not be ignored.

## Size and complexity
- Functions at most about 60 lines (`too_many_lines` is set lower in clippy.toml). Cognitive complexity at most 15. At most 5 parameters.
- Files at most about 400 lines. Split by responsibility, not by arbitrary count.
- No `mod.rs`. Use `module.rs` plus a `module/` directory.

## Async
- No blocking calls in async code. Use `spawn_blocking` for filesystem scans and CPU work.
- No lock held across `.await`. Prefer channels and ownership transfer over locks.
- Document cancel safety on any async function used inside `select!`.
- Every spawned task is owned by a `JoinSet` or equivalent, has a shutdown path, and logs when it exits abnormally.
- Channels are bounded. Decide and document what happens when one is full.

## Serialization
- `serde` types in `karaoke-protocol` only. Domain types in core do not derive serde unless the ADR says so.
- Incoming messages use `#[serde(deny_unknown_fields)]`. Enums use explicit tagging.
- Every wire type has a snapshot test.

## Logging
- `tracing` macros with structured fields. Message text is a short constant, data goes in fields.
- Never log secrets (host token, PIN).

## Documentation
- `missing_docs` is denied: every public item has a doc comment saying what it is and any invariant it keeps. Public functions that can fail document their errors.
- Private code gets comments only for "why", never for "what".
- Keep docs/STATUS.md and docs/SPEC.md current in the same commit as behavior changes.

## Dependencies
- Prefer `std`. Every external crate needs an entry in docs/DEPENDENCIES.md and must pass `cargo deny`.
- Suggested defaults (confirm in ADR): `tokio`, `axum`, `serde`, `serde_json`, `thiserror`, `tracing`, `tracing-subscriber`, `camino`, `unicode-normalization`, `proptest`, `insta`, `tokio-util` (for `CancellationToken`).
- Pin versions with `Cargo.lock` committed. No git dependencies. No wildcard versions.
- Avoid crates that are unmaintained, single-maintainer without recent releases, or that pull large transitive trees for small gains.

## Commits and reviews
- Commit messages: imperative subject under 72 chars, body explains why.
- One logical change per commit. Separate `test-change:`, `refactor:`, and `feat:` commits.
- Every PR or hand-off follows the report format in AGENTS.md.
