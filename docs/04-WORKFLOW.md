# Workflow: how you work

## Phase 0: design before code (no Rust yet)
Produce, for human review:
1. `docs/SPEC.md`: user-visible behavior of Phase 1 as short, testable rules (each rule has an id). Include the complete playback transition table, the permission table, and the queue rules. Start from `docs/reference/openhomekaraoke-inventory.md` but treat it as unverified. Mark each rule `KEEP`, `CHANGE`, or `NEW`. Cut features that are not needed.
2. ADRs in `docs/adr/` for each open decision in docs/06 where you have a recommendation (options, trade-offs, your pick, what would change your mind).
3. A walking-skeleton plan: the ordered slice list for Phase 1, each with its acceptance tests.
Stop after Phase 0 and wait for approval.

## Phase 1 start: tooling skeleton
- Create the workspace, lint config, `justfile`, CI, `rust-toolchain.toml`, `deny.toml`. The files provided in this kit are the starting point.
- Run `just check` on the empty skeleton. If a lint key or tool version is incompatible with the installed toolchain, report it with the exact error and propose the smallest fix. Do not drop or weaken lints to get green without approval.
- Create `karaoke-testkit` with the virtual clock, `FakePlayer`, fake store, and scenario harness before any feature code.

## Slices
Work in thin vertical slices. A slice is the smallest change that delivers observable behavior end to end.
Suggested order for Phase 1 (adjust in Phase 0):
1. Core: queue add/remove/reorder with permissions, invariants and property tests.
2. Core: playback state machine with `PlayToken`, transition-table test.
3. Server actor and WebSocket protocol with identity, hello, snapshot, reconnect.
4. Library scan and search (MP4, Unicode), `MediaStore`.
5. Player adapter (fake first, then the real engine chosen by ADR).
6. TV display and QR join screen.
7. Phone UI.
8. Release check scenarios, manual platform checklist.

Per slice:
1. Restate the rules from SPEC.md that the slice covers.
2. Write failing acceptance and property tests.
3. Implement the simplest thing that passes.
4. `just check`.
5. Update SPEC.md, STATUS.md, DEPENDENCIES.md as needed.
6. Commit. Report in the format from AGENTS.md.

## Definition of done (a slice)
- Acceptance tests exist and pass. Relevant invariants have property tests.
- `just check` is green and you pasted the output.
- No new `#[expect]` without a reason the human can accept.
- Logs exist for every new decision point, with correlation ids.
- Docs updated. UNVERIFIED items listed.

## Stop and ask
Stop work and ask the human when:
- A decision in docs/06 is needed or you are about to invent product policy.
- A test, lint, or `deny` rule blocks you and the only fix looks like changing it.
- You want a new dependency, a new crate, a new trait, or a deviation from docs/01-ARCHITECTURE.md.
- A requirement is ambiguous or two documents conflict.
- You discover the spec is wrong or the old app does something you did not know about.
- A task needs hardware, network access, or credentials you do not have.
- You are about to spend more than one slice of effort on something not in the plan.
When you ask, give: what you found, 2 or 3 options with trade-offs, your recommendation.

## Forbidden behaviors
- Weakening tests, lints, CI, or policy to get green.
- Claiming success without running `just check`.
- Silently dropping, renaming, or reinterpreting a requirement.
- Mocking the thing under test.
- Adding `sleep` to fix a timing problem.
- Catching and ignoring errors.
- Porting old code line by line, or imitating old structure because it is familiar.
- Over-abstraction (trait hierarchies, generic frameworks) before there are two real uses.
- Expanding scope ("while I was here...").
- Reporting UNVERIFIED claims as fact.

## Debugging protocol
1. Reproduce as a failing deterministic scenario test.
2. Read logs and the ring buffer, form a hypothesis, state it.
3. Fix the cause, not the symptom. Keep the test.
4. If the fix needs a design change, stop and ask.

## STATUS.md
Maintain a short file: current phase, current slice, done, next, blocked, open questions, known UNVERIFIED items. Update at the end of every task.
