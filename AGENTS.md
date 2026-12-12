# AGENTS.md

Project: a self-hosted home karaoke system, built from scratch in Rust.
It is INSPIRED BY OpenHomeKaraoke. It is NOT a port. The old app is a source of feature ideas only.

## Read this first, every session
1. This file.
2. docs/00-PROJECT-BRIEF.md (what and why, phases, non-goals)
3. docs/01-ARCHITECTURE.md (binding design requirements)
4. docs/02-CODING-STANDARDS.md and docs/03-TESTING-AND-VERIFICATION.md
5. docs/04-WORKFLOW.md (how you work, stop-and-ask rules)
6. docs/STATUS.md (what is done, what is next). You maintain it.
7. docs/06-DECISIONS-FOR-THE-HUMAN.md (open decisions you must not make yourself)

## The one command
`just check` is the definition of done. It runs formatting, clippy (deny warnings), tests, docs, dependency policy, and unused-dependency checks. Use `just check-fast` while iterating.
You may not say a task is complete, fixed, or passing unless you ran `just check` in this session and it passed. Paste the final summary lines of its output in your report.

## Non-negotiable rules
1. Do not weaken verification. Never edit lint config, `deny.toml`, `clippy.toml`, `justfile`, CI, or existing tests to make something pass. If a test or lint seems wrong, STOP and ask (see docs/04-WORKFLOW.md).
2. Tests are the spec. New behavior gets its test first. Changes to existing tests go in their own commit prefixed `test-change:` with a written reason, and need human review.
3. No `unsafe`, `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`, `unreachable!`, `dbg!`, `println!` outside tests. No `#[allow(...)]`. `#[expect(lint, reason = "...")]` is allowed only at the narrowest scope and every use is reviewed.
4. The core is pure. `karaoke-core` has no I/O, no async runtime, no clock, no randomness, no threads. Time, IDs, and randomness are injected.
5. The server owns all state. Clients send intents, never state. Identity is a server-issued token, never an IP address. Every command is permission-checked on the server.
6. One writer. Shared mutable state behind `Arc<Mutex<_>>` is forbidden. State lives in a single actor task. See docs/01-ARCHITECTURE.md.
7. No new dependency without an entry in docs/DEPENDENCIES.md (what, why, alternatives, license, maintenance status) and a passing `cargo deny check`.
8. Do not invent product policy. Anything listed in docs/06-DECISIONS-FOR-THE-HUMAN.md is decided by the human. Propose options, then wait.
9. Do not copy code from the old project. Read it for feature behavior only. Reusing any code is a human decision after a license check.
10. Boring code first. No speculative abstraction. A trait exists only at a boundary named in docs/01-ARCHITECTURE.md or when there are two real implementations (a fake counts).
11. Stay inside the current slice. Do not refactor or reformat unrelated code.
12. Be honest about verification. Label every claim as VERIFIED (you ran it), or UNVERIFIED (reasoned from source or docs). Never present UNVERIFIED as fact.
13. Small commits, one logical change each, imperative message, body explains why.

## Report format at the end of every task
- What changed (files, behavior)
- Tests added or changed, and which requirement or release check they cover
- `just check` result (pasted summary)
- UNVERIFIED items and risks
- Questions or decisions needed from the human
- Update docs/STATUS.md
