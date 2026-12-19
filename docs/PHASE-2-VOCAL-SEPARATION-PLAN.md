# Phase 2 vocal separation plan

Proposed for review. Every supported song in the library is eligible for an instrumental version. The server works through the library in the background and moves songs up when guests queue them. Each song keeps one Library entry and its original video, audio and subtitles.

## What guests and the host see

- **Library.** Both views show an instrumental status on each song. Use **Waiting**, **Preparing**, **Instrumental ready** or **Couldn’t prepare**. If the separator is disabled or unavailable, explain that once on the page. Keep Add available in every state.
- **Guest request.** Adding a song also prioritizes its instrumental. Use the existing Add action. Show the same status next to queued songs so singers can see whether their instrumental will be ready. Duplicate requests for the same source share the work.
- **Now Playing.** Start on Original when the instrumental is still preparing. Let the song start and finish normally. Enable Instrumental as soon as it is ready and leave the selected audio alone. If preparation finishes after the song ends, the result is available for the next performance.
- **Audio control.** Give everyone the Original/Instrumental selector in Queue, both in [guest Shared playback](guest-vocal-separation-mockup.html#queue) and in the [host’s Now Playing card](host-queue-mockup.html). A guest can switch to Original to hear the vocals and back to Instrumental at the same point. The control changes what everyone hears on the shared TV or speakers. A successful switch keeps the same video, subtitles, position and pause state. A failed switch leaves the current audio selected and reports the error. Each new performance starts on Original in the proposed first release.

## Scheduling and recovery

1. **Current song.** While it is loading, playing or paused, it gets the next free worker slot if it needs preparation.
2. **Pending songs.** Prepare them in playback order, using the earliest occurrence of a song if it appears more than once. Recompute the order when the queue changes. Removing or skipping a song lowers its priority if nobody else has queued it.
3. **Remaining library.** Fill spare capacity in stable catalog order. Discover this work from the current catalog, with one running job and a bounded set of jobs needing retry. Include newly scanned songs and completed downloads. Keep this work separate from the playback and download workers.

Finish the job already running, then choose the highest-priority candidate from the latest queue. This avoids losing work on every skip or reorder. It also means the current song may have to wait for one in-flight job. The [feasibility runs](STATUS.md#phase-2-vocal-separation-feasibility) took about 20 seconds per tested track on CUDA and 126–135 seconds on CPU. Those are measurements for three songs. Test whether one in-flight CPU job delays the current song enough to justify preemption before adding it.

Run the separator only on the host, with a single bounded worker, a timeout and local model files. Prefer CUDA when enabled and available. Use a resource-limited CPU path after it passes the playback workload check. If the backend or storage is unavailable, keep the original playable. Apply a bounded retry with backoff to transient job failures, leave permanent failures visible, and allow the host to retry after correcting the cause. Adding duplicate queue entries does not bypass backoff.

## Storage and playback

- Prototype a separate instrumental audio file so the app can keep playing the original video and subtitle streams. Store the result in a server-owned cache outside the catalog with a separate storage budget. Validate the output and publish it atomically. Expose **Ready** only after publication succeeds.
- Associate a result with the source media version and the separator model and settings. Reuse valid results across repeated performances and app restarts. Reconcile a rename against the same source, invalidate a replaced file, and discard results for deleted songs. Recheck source identity before publishing a finished job so a rename, removal or replacement during processing cannot make stale audio selectable. Recover incomplete staging files on restart.
- Accept host and guest audio selection only for the current load generation. Serialize changes and publish the confirmed player selection to everyone, including reconnecting clients. Discard stale requests and callbacks after skip or restart. Verify mid-song switching against an input with a nonzero audio offset and both embedded and external subtitles. Keep the standalone Seek control in the proposed Phase 3 slice.

## Implementation order and release checks

| Slice | Acceptance checks |
|---|---|
| 1. Prepare requested songs and publish status | A fake separator proves that adding a song as a guest raises its priority, the current song wins the next slot, pending jobs follow playback order, duplicate requests share a job, and failures never stall playback. Host and guest Library and Queue views show the same status after reconnect. |
| 2. Switch audio in Now Playing | A real headless mpv spike demonstrates same-position audio switching while playing and paused, including subtitle and timing preservation. Automated scenarios cover both roles, competing switches from two guests and convergence on reconnect, Original fallback, a result arriving mid-song, and stale actions after skip. |
| 3. Prepare the rest of the library | Verify the background sweep yields its next slot to requested songs and respects worker and storage limits. Cover download, rescan, rename, replace, delete, restart and staging recovery. Run the cold-start offline check with local model files, the attached-TV workload for the enabled backends, and the Compose deployment check. |

The user approved shared audio control for both roles. The Original default for each performance is proposed. Backend integration, packaging and physical-TV performance remain UNVERIFIED.
