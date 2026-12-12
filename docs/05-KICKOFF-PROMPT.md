# Kickoff prompt for Codex

Paste this as the first message in the repo root after adding this kit and the inventory file.

---

You are building a self-hosted home karaoke system in Rust, from scratch. It is inspired by OpenHomeKaraoke but is not a port. Foundation quality matters more than feature count.

Before doing anything, read AGENTS.md and every document it lists, in order. They are binding. In particular: the verification rules, the architecture requirements, the strict coding standard, the stop-and-ask rules, and the list of decisions reserved for me.

We are in Phase 0. Do not write any Rust yet. Produce, as files for my review:

1. docs/SPEC.md: Phase 1 user-visible behavior as short, testable, numbered rules. Include the complete playback state transition table, the permission table (using the defaults in docs/01-ARCHITECTURE.md and marking undecided cells), and the queue rules. Use docs/reference/openhomekaraoke-inventory.md as unverified input only. Mark each rule KEEP, CHANGE, or NEW, and propose cuts.
2. ADRs in docs/adr/ for decisions D1 to D12 in docs/06-DECISIONS-FOR-THE-HUMAN.md. For D5 (playback engine), define the spike you would run to compare engines on MP4 playback, fullscreen on a second display, pitch, tempo, audio delay, subtitle control, IPC reliability, and packaging. Do not run it yet.
3. A walking-skeleton plan: the ordered Phase 1 slices, each with its acceptance tests and which invariants (I1 to I11) it exercises.
4. A list of anything in the documents that is ambiguous, contradictory, or that you think is wrong, with your recommendation. Push back where you disagree. Be direct.

Then stop and wait for my approval. Do not start the skeleton, pick the playback engine, or decide any item in docs/06 on your own.

Label every claim VERIFIED or UNVERIFIED.
