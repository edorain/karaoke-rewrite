# Phase 1 walking skeleton

UNVERIFIED plan. In each slice, observe the acceptance test fail first. Use a seeded virtual clock and the actual core. Run the full workspace gate before reporting a slice green.

| Order | Deliverable and rules | Acceptance evidence |
|---|---|---|
| 1 | Workspace and testkit | Pin the toolchain, register dependencies and run just check on the skeleton. Exercise virtual time, fake player and store before feature code. |
| 2 | Queue and permissions · S02, S04, Q01–Q02 | Generate command sequences. Check unique entries (I1), rejection atomicity (I2), exactly one revision per mutation (I3), determinism (I4), both roles for every row (I5) and survivor order (I7). Add duplicates, reject a forged owner, and clear pending entries during playback. |
| 3 | Playback · P01–P03 | Drive every table cell. Test empty-to-active, last-to-idle, restarts and skips in each active state, consecutive bad files and late Ended. Check single advance (I6), stale callback immunity (I10) and valid current entry (I11). |
| 4 | Actor and wire · S02, S04, W01–W05 | Snapshot-test each message. With real sockets test same-IP guests, same-token tabs, both serializations of competing edits, stale revisions, retry and ID conflict (I8). Inject a mutation at the snapshot boundary (I9). Fill each channel. Test malformed frames, forged role, LAN reuse of a host token and disconnect during playback. Verify bounded shutdown and redacted diagnostics. |
| 5 | Local library · S03 | Scan mixed case extensions, combining marks, CJK, emoji, unreadable names and symlink loops. Rescan during playback, remove a queued file and confirm recovery when its turn arrives. |
| 6 | Linux player · P01–P03, W05 | Run the same adapter contract with fake and real mpv. Force an exit during load and bound shutdown. Manually check fullscreen placement, sound routing and return to idle on the attached TV. |
| 7 | Offline TV and phone UI · S01–S04, Q01–Q02, P03, W01–W03 | Decode the displayed QR, join, rename, search, queue and use all guest transport controls. Check attribution after rename, host reorder, two tabs, loss of Wi-Fi and recovery. |
| 8 | Release · all rules | Automate release_check_phase1_offline_two_guests in the server scenarios using real WebSockets and fake boundaries. Cold-start offline, queue as two guests, reorder and skip, reconnect during playback and advance to idle. Run just check, slow verification, fuzz and soak, then record the real host/TV checklist separately. |

For the [Docker Compose deployment](DOCKER.md), repeat the physical release check with the image already loaded, internet disconnected, and the host firewall enabled with no guest-port allow rule. Confirm two phones can join through the published LAN port using the same current invitation, can switch to Host mode with their respective identities, and can return to Guest mode. Verify the dedicated local Host and TV listener stays local and mpv plays on the attached TV with sound.
