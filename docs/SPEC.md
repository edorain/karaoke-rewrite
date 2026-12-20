# Phase 1 behavior contract

Verification notes identify exercised behavior. KEEP identifies a feature described by the legacy README. CHANGE identifies a deliberate change to the design described in the project brief. NEW identifies a rewrite contract. Legacy behavior has not been exercised. D1–D12 govern policy.

## Session and library

- **S01 KEEP** Cold-start on Linux with a directly attached TV and a local MP4 library. The host serves all phone assets and generates the QR locally. Idle shows the LAN join URL and QR. Between songs show the incoming title and singer while loading. An empty queue shows an invitation to add a song.
- **S02 CHANGE** Issue an opaque 128-bit random identity token and an editable default name. For a new guest identity, the server randomly selects a name from a bundled list of animals, available offline. Names may coincide. Use a different connection ID per tab. Reconnecting with the same token restores identity and the current name for this server session. Display the singer's current name on their entries. A host restart starts a fresh session.
- **S05 NEW** The guest Session page offers a default icon and four bundled animal pictures. A singer can change only their own picture. The server validates preset IDs, publishes the selection with the singer profile, and restores it on same-token reconnect for the session. A repeated selection changes no revision. Pictures are available offline.
- **S03 KEEP** Scan the configured root at startup and on host rescan. Publish one catalog replacement on successful completion. Preserve the previous catalog on root failure. Skip unreadable files, symlinks and non-UTF-8 paths with scan warnings. Accept .mp4 case-insensitively. Preserve title spelling. Match substrings using case folding and NFC on both operands. Order ties by exact relative path. Revalidate root containment when opening a song. Retain queued metadata across rescans and advance with a visible error if the file later fails to open.
- **S04 NEW** Apply the permissions below on the server before any mutation. Only the dedicated loopback endpoint may grant Host. Authenticate the connection and check Origin and Host on upgrade. Internal scan and player messages are unavailable on the client wire.

The host controls link to the TV display at `/tv`. Its idle view advertises the configured guest origin with a locally generated QR, or shows setup guidance if the guest origin is loopback. The display uses the public WebSocket state for the incoming title and singer. VERIFIED in route and response tests for host navigation, local assets and join URL selection. The attached-TV check is recorded separately.

With a configured library and non-loopback guest origin, fullscreen mpv automatically presents the centered join QR, guest URL and invitation at startup and whenever playback returns to Idle. The idle presentation is stopped before loading a song, and both use the configured display output. Headless playback omits the automatic screen.

On Compose startup, the host terminal shows the same join QR, the guest URL and the local TV link. The terminal banner can be disabled with `KARAOKE_STARTUP_QR=false`. A loopback or unspecified guest origin suppresses the startup QR.

## Shared TV join QR

- **QR01** The local TV page displays the configured LAN join QR while idle. A LAN origin is required to enable the playback overlay. Both roles can explicitly show or hide the join QR during active playback. Repeated requests for the same value are no-ops.
- **QR02** The guest phone's fourth navigation tab is Session, which retains the existing singer profile settings and bookmark. Its TV display card contains the shared Show join QR on TV switch. While idle, show it as enabled and disable changes. During loading, playing and paused playback, reflect the shared preference from the server. The persistent playback header retains Pause and Skip.
- **QR03** Show the QR over the top-right of the actual mpv video when requested, using the same join URL as the idle screen. Maintain the preference across song advancement and Restart, restore it for a reconnecting client, and reset it when playback becomes idle or the server restarts. The overlay must not alter playback or subtitle selection. If the player cannot apply the overlay, log the failure and continue playback.

VERIFIED in filesystem and server tests for S03. The blocking worker publishes startup and on-demand scan reports through the actor. A failed root scan retains the previous catalog. Browse uses `GET /library` with optional `q` and `offset` query parameters, returning up to 100 entries with a continuation offset and recent scan warnings. The title is the filename stem with its original Unicode spelling. Linux checks containment and symlink resolution when a source is opened. A filesystem-to-core test exercises a removed queue entry and the next load. The real player handoff remains UNVERIFIED.

| Intent | Host | Guest |
|---|---|---|
| Add own request, rename self, select own picture, remove own pending entry | Allow | Allow |
| Skip, pause, resume, restart, volume | Allow | Allow |
| Reorder, remove any pending entry, rescan | Allow | Deny |
| Seek (Phase 3) | Allow | Deny |
| Select subtitles and adjust lyric timing (Phase 3) | Allow | Allow |
| Rename a library song (Phase 2) | Allow | Deny |
| Delete a library song (Phase 2) | Allow | Deny |
| Download and queue (Phase 2) | Allow | Allow |
| Clear pending entries (Phase 2 UI), system administration (reserved) | Host only when implemented | Deny |

## Queue and playback

- **Q01 CHANGE** Append each intentional request with a fresh EntryId and the authenticated singer. Allow duplicate singer/song pairs. If idle, promote the head immediately. Render the current entry, next pending entry and full ordered pending list from the same revision.
- **Q02 NEW** Move a pending ID after another pending ID or to the front. Reject a missing ID, self-anchor, current-entry edit or unauthorized removal. A move to the existing position succeeds without a revision bump. Remove and move preserve the relative order of all unaffected entries. Clear drops only pending entries and preserves current playback and token.

VERIFIED in core and in-process server tests. Q01 and Q02 cover request attribution, duplicate entries, idle promotion, ownership, reorder, pending-only clear and revision behavior. Actor tests cover session join, authenticated rename, and host downgrade. Live browser and WebSocket deployment remain UNVERIFIED.

- **P01 NEW** The following table covers all playback inputs. Permission and argument checks precede it. “Advance” consumes the pending head and loads it with a new token, or goes Idle. “Reload” loads the same entry from zero with a fresh token and starts playing when ready. Rejection leaves state and revision unchanged. Ignore means no broadcast or engine action.

| Input | Idle | Loading | Playing | Paused |
|---|---|---|---|---|
| Add valid song | Load it | Append | Append | Append |
| Skip | Reject | Advance | Advance | Advance |
| Restart | Reject | Reload | Reload | Reload |
| Pause | Reject | Reject | Pause → Paused | No change |
| Resume | Reject | Reject | No change | Resume → Playing |
| Seek to a position within the current load (Phase 3) | Reject | Reject | Seek, remain Playing | Seek, remain Paused |
| Select subtitles or adjust lyric timing (Phase 3) | Reject | Reject | Adjust, remain Playing | Adjust, remain Paused |
| Set volume (integer 0–100) | Store for next load | Set | Set | Set |
| Loaded, current token | Ignore | Play → Playing | Ignore | Ignore |
| Ended, current token | Ignore | Advance | Advance | Advance |
| Error, current token | Ignore | Report and advance | Report and advance | Report and advance |
| Position, current token | Ignore | Ignore | Update if changed | Update if changed |
| Any callback, stale token | Ignore | Ignore | Ignore | Ignore |
| Pending queue edit, rename or catalog update | Stay Idle | Stay Loading | Stay Playing | Stay Paused |

- **P02 NEW** Only Loading, Playing and Paused carry a current entry. Issue one load generation per promotion or restart. Invalidate the old generation before invoking replacement I/O. Map engine errors and unexpected process exit to Error for the affected generation. Preserve order if two consecutive files fail. Never have the adapter independently select the next song.
- **P03 KEEP** Guests and host see the same pause state and volume. An equal volume assignment is a no-op. An out-of-range value is rejected. Position events carry elapsed media time, and snapshots include the last accepted position.

VERIFIED in core, fake-player and server worker tests. Tests cover both roles, all four playback states, FIFO advancement, generations, stale observations, engine startup errors and shared position and volume updates. A server with a configured library starts at mpv's 100 percent default or the explicit `KARAOKE_VOLUME` value. A worker opens media through the library and passes the checked descriptor to mpv. The headless smoke test exercised real mpv IPC and end-of-file cleanup. Attached-TV playback is checked separately.

## Wire and recovery

- **W01 NEW** All frames carry protocol_version=1. Hello is the first application frame. A tokenless Hello creates an identity. Welcome returns client_id, role and the newly issued token only to that connection. Persist it at the browser origin. An unrecognized token returns an invalid-session error and closes the connection. Clear that saved token and join afresh. Never include tokens in snapshots, broadcasts or logs.
- **W02 NEW** Join is one actor turn. Enqueue Welcome and a snapshot at revision R, register the connection for subsequent revisions, then process the next mailbox item. Use the same FIFO for initial and live frames. A state-changing command emits one Event frame containing an ordered batch of all public changes at R+1. Apply the entire batch before rendering. Ignore older or equal revisions. On a gap, reconnect and replace local state with a snapshot. Reconnect always snapshots, including when last_revision equals R.
- **W03 NEW** Each command receives a private Accepted(command_id, revision) or Rejected(command_id, reason). Successful no-ops acknowledge the current revision. Broadcast the batch before the private acknowledgement. Cache the last 256 evaluated outcomes per client within the session, shared across its tabs. Check current authority before disclosing cached outcomes. A retry of identical content returns its cached result without a second mutation. Reusing the ID with different content is a conflict. Check expected_revision after deduplication. Outside the window, resync and require a fresh user intent for uncertain outcomes.
- **W04 NEW** Start with 64 KiB inbound frames, 20 commands per second per connection with a burst of 40, 256 inbound mailbox slots and 64 outbound frames per connection. Reject unknown fields, invalid ranges and invalid versions. Close malformed connections that cannot supply a command ID. On inbound saturation return Busy before admission, without caching the rejection. Internal producers await capacity with cancellation. Drop slow outbound connections and let them resnapshot. Ping/Pong changes no session state.
- **W05 NEW** Keep diagnostics local to the host. Trace command outcome and correlation IDs. Expose the current public snapshot and last 128 diagnostic events only in development. Cancel and join workers during shutdown. Bound player termination and reap the subprocess. A failed player operation must surface to the requester or session even if no pending song remains.

The development server uses snake-case JSON message tags in `type` and 32 hexadecimal characters for bearer tokens. New singers receive a `Singer N` display name. Renames must contain visible text, with at most 80 characters and no control characters. One session accepts up to 1,024 singer identities and 256 live connections. These limits bound retained identities and per-connection queues.

VERIFIED in-process and over loopback WebSockets. The actor orders Welcome, Snapshot, revision batches and private receipts. The two-guest offline scenario exercises same-token tabs, distinct singer ownership, reconnect state, host reorder and skip, and playback advancement. In-process tests cover cached receipts and host-to-guest authority changes, backpressure, rate limits and redacted diagnostics. Local JavaScript tests cover atomic batch application, reconnect with a saved token and fallback to a new identity after an invalid token. Browser behavior across physical devices is checked separately.

## Scope boundary

Phase 2 introduces downloads, library management, confirmed clearing and vocal separation. Phase 3 adds seek, pitch, tempo, delay, subtitle controls and formats. Defer browser TV playback and restart persistence. Voice input is out of scope. The Phase 1 tests cover the queue-clear domain rule without exposing a Phase 1 clear button.

## Phase 2 first slice: pasted URL downloads

D12 and D13 govern this slice. See [status](STATUS.md) for verification.

- **DWL01** Guests and the host can submit a pasted HTTPS URL for a single YouTube video. The server validates the URL, extracts the video ID and passes a server-built URL for that ID to the downloader. Reject playlists and unsupported URLs before starting a job.
- **DWL02** Run one download at a time in request order. Admit up to eight distinct pending or running jobs in total and one pending or running request per client identity across all its tabs. Requests for the same video ID and settings share one job. An eligible requester can join an existing job even when all eight slots are occupied. Report when capacity is full. Time out a download after ten minutes of running time.
- **DWL03** Only the host can cancel a pending or running job. Cancellation applies to all requesters. Report status and the final outcome privately to each requester across their tabs, and restore it on reconnect with the same session token. Keep each client's latest request and outcome for the session.
- **DWL04** Use a single MP4 stream with audio and video, limited to 512 MiB. Stage it outside the searchable catalog, verify the media and install it atomically without overwriting existing songs. Make it searchable on success. Legacy download-only intents use the existing add-to-queue action for playback. The phone pages use [Download and Queue](#phase-2-download-and-queue-follow-ups). Failure, timeout and cancellation clean up staged files and leave existing playback and library entries intact.
- **Acceptance** First use a fake downloader while an existing song plays. Verify both roles can request, guest cancellation is rejected, duplicate requests share one job, and requesters receive the outcome. Exercise queue bounds, success, failure, timeout and host cancellation. Verify the pinned yt-dlp artifact and a real acquisition before enabling the adapter in a release. YouTube search and quality and subtitle options follow in later slices.

## Phase 2 second slice: YouTube search

- **YTS01** Guests and the host can explicitly search YouTube from the phone page when the pinned download tool is enabled. Send a trimmed query of 1–128 characters with no control characters. Return up to ten video results in provider order.
- **YTS02** Search the provider through the pinned executable in metadata-only mode. Limit concurrent searches across both listeners, time out a stalled provider, and show empty, busy and unavailable states. Search leaves the library, queue and playback alone.
- **YTS03** A result's Download button submits the same Download and Queue intent as a pasted link. The server validates the video URL and applies the existing admission and private-outcome rules.

## Phase 2 third slice: download quality and captions

- **DWQ01** Guests and the host can select Best available, Up to 360p or Up to 720p when requesting a download from a search result or pasted link. Use a single MP4 stream with audio and video and the existing size limit. Older download intents retain Best available with captions off.
- **DWQ02** When selected, embed available creator captions in the MP4. Exclude auto-generated captions and live chat. A video without creator captions can still be installed.
- **DWQ03** Requests for the same video with identical settings share one job. Different settings use separate job slots and identifiable library copies. Preserve the existing limits, cancellation, private outcomes and no-overwrite behavior.

## Phase 2 private download feedback

- **DWF01** Guest and host pages show a sticky banner for the requester's latest download. The banner stays within the viewport while scrolling search results or viewing Queue. Failures include a Details button. A live region announces status and errors without moving focus.
- **DWF02** Distinguish a time limit, full download queue, busy requester, unavailable downloader and invalid link. Show a generic message for other failures. Keep a bounded excerpt of failed subprocess output in server logs.
- **DWF03** Show the video identifier and selected quality and captions in failure details when available. Restore terminal job details privately to the same identity after reconnect. Retry a failed or timed-out job with the original video and settings. A temporary admission rejection can be retried from the same tab with the attempted settings.
- **DWF04** Guests and the host can dismiss their latest download success banner. Keep that success hidden during navigation, reconnect and reload in the same tab. Show the next download outcome as usual, including failure details and retry.
- **Acceptance.** Chromium with a local downloader fixture exercises a failure from the last search result and another while viewing Queue at 320 CSS pixels. Check status visibility, playback control access, stable focus, requester privacy, reconnect, and retry with the same settings. The actor scenarios exercise timeout details and the queue-full rejection.

## Phase 2 download and queue follow-ups

- **DWQ04** One action on a YouTube result or pasted link requests a download and immediately adds an entry to the shared karaoke queue under the authenticated singer. The queue shows the video ID and download status until the catalog title is available. Replaying a command preserves the entry. Intentional requests for the same copy can have separate queue entries backed by one job.
- **DWQ05** Publish the validated MP4 to the catalog and make the same pending entries playable in a single revision. Playback advances to the first ready song in queue order. Earlier downloads keep their positions and become eligible for the next advance once ready. If no ready songs remain, playback goes idle. A ready download can start automatically while idle, and readiness leaves an active load alone.
- **DWQ06** Reorder, removal and clear apply to downloading entries under the same permissions as other pending songs. Removing an entry leaves the download job in place, and the downloaded song can still join the library. Completion never restores a removed entry. Failure, timeout or host cancellation removes the remaining entries for the job and reports the outcome privately to requesters. A retry submits the same settings with a new command.
- **Acceptance.** Cover both entry points, immediate queue visibility, readiness, replay, retry, shared downloads, removal and clear before completion, failure, timeout and cancellation without disrupting current playback.

## Phase 2 guest phone preview

- **UI01** The guest listener serves the phone layout at `/`, the TV join QR destination. `/preview` also opens the guest layout. Library, Queue, YouTube and Session share a connection. While a song is loading, playing or paused, a compact sticky row replaces the Karaoke brand and hides the healthy connection indicator. Connection problems remain visible. The row shows the current title, singer, playback status, Pause or Resume, Skip, and Up Next when a song is queued. The current title stays still and truncates to one line. Only an overflowing Up Next title scrolls, and reduced motion keeps it static. Selecting the track summary opens Queue, which shows the full current title and elapsed time and offers Restart and Volume. The Karaoke header returns when playback is idle. Navigation preserves the current screen on reload.
- **UI02** Render Now Playing, Up Next and the ordered queue from the same server revision. Keep queue ownership, playback availability, singer identity and reconnect behavior from S02, S04, Q01–Q02 and P01. Render elapsed time from the server. Serve all page assets locally.
- **UI03** Show title search and catalog pagination on Library and the singer-name form on Session. Enable YouTube forms when the server advertises downloads. Apply the quality and caption choices to both download entry points and show the requester's outcome in the sticky banner.
- **UI04** The guest sticky header and dock have backgrounds that reach both viewport edges. The header stays solid behind playback controls and fades at the lower edge. The playback row uses space below it for separation. The row and bottom navigation retain their inset layout.
- **UI05** Guest buttons and links use a pressed state in place of the browser tap highlight. Keyboard focus remains visible.
- **UI06** Guest Queue keeps the current song, Restart, audio selection and Volume visible. Pitch, Tempo, Subtitles, Find lyrics and lyric and video timing are in a Playback settings disclosure, closed on page load. The first pending entry is visible without scrolling on a 320 × 568 CSS pixel viewport with short song titles and no download banner or additional audio choices. Opening the disclosure exposes the same shared controls.
- **UI07** Both phone interfaces use short animation effects for control presses, opening settings and displaying feedback. Guest page changes fade into view. Newly confirmed pending rows fade in, and changed queue positions animate using stable entry IDs after rendering the server-confirmed order. Starting a queue drag stops in-progress row movement. Reduced-motion preferences disable these effects, including cancellation of ongoing queue movement when the preference changes.

## Phase 2 library browsing

- **LIB01** Guests and the host can sort local songs by normalized title A–Z or Z–A. A–Z is the default. Both directions break title ties by exact relative path in ascending order and preserve the displayed title.
- **LIB02** The folder filter lists the exact library-relative parent folders of catalogued songs. All folders is the default. A selected folder includes its direct songs only. Library root selects songs directly under the configured library root. The folder list comes from the whole catalog, independent of title search and result pagination.
- **LIB03** Apply title search, folder selection and ordering before paging. Changing any of those controls starts at the first page. If the catalog changes while paging, replace the results from page one. If the selected folder disappears, browse all folders.

## Phase 3 transliterated catalog sorting

- **LIB10** In both Library views, sort A–Z and Z–A by the normalized title with mapped Han characters replaced by their default toneless Mandarin Pinyin syllables. Concatenate syllables and preserve other characters. Use the same exact relative path tiebreaker in ascending order for both directions. Titles, song IDs, folder names, and normalized original-title search retain their existing spelling and behavior. Apply the order on the server before pagination. Polyphonic characters use the dictionary's default reading, and unmapped characters keep their normalized Unicode order. The dictionary is bundled for offline operation.

## Phase 2 host controls

- **HOSTUI01** The loopback host listener serves the desktop controls at `/` and redirects `/admin-preview` to `/`. The controls link to `/tv`. The guest listener serves its own layout at `/` and returns 404 for `/admin-preview` and the host stylesheet.
- **HOSTUI02** Show Now Playing, Up Next, playback controls, the queue and searchable library together on desktop. Use the host session and server intents for rescan, reorder, removal, playback, singer name and downloads. Show active download jobs with Cancel when the server reports host jobs.
- **HOSTUI03** In the host Library, keep each song title and its actions side by side when the row has room. When space is tight, let the title use the full row width above Add, Rename and Delete. Wrap the actions within the row as needed.

- **HOSTUI04** The live host queue exposes a drag handle on each pending entry when at least two are waiting, including downloading entries. Dropping on the upper or lower half of another pending row moves the dragged entry before or after it via Q02, using the displayed revision. Highlight the insertion edge during the drag. Cancel the gesture on queue redraw, connection loss or drag cancellation. Render the reordered queue only after server confirmation. Keep the existing Up and Down buttons available for keyboard and touch use.
- **HOSTUI05** Keep the desktop sticky playback panel compact with current and next song, transport, volume, seek and download feedback. Put detailed tuning, subtitles, lyric lookup and normalization in a separate Playback settings disclosure, closed on page load. Opening it does not increase the sticky panel height. Enabled Pause and Resume text has at least 4.5:1 contrast at rest and on hover.
- **HOSTUI06** When a confirmed queue edit redraws the list, retain focus on the same entry and action if available. If a reorder reaches the opposite end of the queue, focus the remaining move action. If the focused entry disappears, focus an available action on the adjacent entry or the queue heading.

## Phase 2 confirmed queue clear

- **Q03** The host controls offer Clear queue when the session is live and songs are pending. Ask for confirmation before sending the existing host-only clear intent. Cancel leaves the queue intact. Close the confirmation if the connection drops or the pending queue changes. Submit against the latest displayed revision so an unseen session change cannot clear a different queue. A successful clear preserves the current track and playback state under Q02, and all clients see the empty pending queue.

## Phase 2 library rename

- **LIB04** The host can rename a catalogued MP4 from the host controls. The new title is a filename stem of at most 251 UTF-8 bytes, with visible text and no separators or control characters. Preserve the folder, extension spelling and new title spelling. The new path is the new SongId under D6.
- **LIB05** Reject edits when either the source or destination is current or pending. While the worker checks and moves the files, reject competing renames and queue additions targeting either ID as Busy. On success, the catalog publishes the new ID and retires the old one before the private command receipt. A repeat of the in-flight command ID waits for the same result.
- **LIB06** Move same-folder, same-stem `.srt`, `.vtt`, `.ass`, `.ssa` and `.lrc` files, including language suffixes such as `.en` and `.zh-Hant`. Preserve the subtitle suffix and extension spelling. Reject ambiguous ownership and occupied paths. Move the video after its companions and restore earlier moves on failure. Keep playback and pending requests intact.

## Phase 2 library deletion

- **LIB07** The host can permanently delete a catalogued MP4 from the host controls. The confirmation names the exact library-relative path and includes its matching subtitles. Cancel leaves the files intact. Close the confirmation on disconnect or catalog change. Submit against the displayed session revision.
- **LIB08** Apply the LIB05 queue protections to the deleted song. Serialize deletes with scans and renames in the library worker. Reject competing edits and additions targeting the reserved song while deletion is in flight. Publish the removal to all clients before acknowledging the host. A retry with the same command ID receives the same outcome.
- **LIB09** Use LIB06's subtitle ownership rules and reject ambiguous ownership, symbolic links and non-regular files. Stage the companions and then the video in a private directory on the same filesystem. Restore staged files if a move fails. Once all files are staged, retire the song and purge the staged files. Log any cleanup failure. A failed cleanup can leave files in the staging directory.

## Phase 2 requested instrumental preparation

- **VOC01** When enabled, prepare local songs requested through Add. Use one separate host worker. Finish the active job, then check the current song followed by pending requests in playback order. Compute priority from the latest queue. Repeated performances share the result for the same song ID during the session. Slice 3 extends this order to the rest of the library.
- **VOC02** Both Library views show preparation below the song title. Both Queue views show it below the singer for pending requests and in the current song’s playback card. Use Waiting to prepare, Preparing instrumental, Instrumental ready, and Couldn’t prepare instrumental. Both roles receive the same status on reconnect. If preparation is unavailable, explain this once in Library and keep Add available.
- **VOC03** Continue original playback through every preparation outcome. Opening the source, running the helper and validating its output happen off the playback and session actors. Publish Ready after validation, a source identity recheck and an atomic rename into the private instrumental cache.

### Local separator helper

Set `KARAOKE_SEPARATOR_BIN` to an absolute executable path to opt in. The helper must exit successfully for `--check` when its local model and runtime are ready. With no arguments, it reads the original MP4 from seekable standard input and writes a single FLAC audio stream to standard output. The helper must align its output with the original video timeline, preserving stream timing through separation. For example, a primary audio stream that starts after video needs the corresponding leading silence in the FLAC. For tools that require a seekable path on Linux, use `/proc/self/fd/0`. The helper runs on the host and should use local model files. The server also needs `ffmpeg` to decode and validate the output. A failed startup check leaves preparation unavailable.

The worker stages and publishes audio in a private cache outside the catalog. By default the cache lasts for one process. Set `KARAOKE_SEPARATOR_CACHE_DIR` to an existing writable directory and `KARAOKE_SEPARATOR_CACHE_KEY` to a version for the backend, model and settings to reuse results across restarts. Use 1–64 ASCII letters, digits or underscores for the key and update it when those settings change. `KARAOKE_SEPARATOR_CACHE_BYTES` sets the shared FLAC budget in bytes and defaults to 2 GiB. The optional [Compose instrumental images](DOCKER.md#enable-offline-instrumental-preparation) support the checksum-pinned HTDemucs CPU/CUDA model and the user-selected Mel-Band Roformer CUDA model. The latter takes a read-only local checkpoint and configuration, verifies both checksums before use, processes float32 PCM and outputs 24-bit FLAC. It must operate without downloading model files and use a distinct cache key.

## Phase 2 shared audio selection

- **VOC04** With a separator configured, Now Playing offers Original and Instrumental to the host and guests. A server session begins with Original as the shared preference. A confirmed selection sets the preference for subsequent loads, including Restart. When Instrumental is preferred, select it before playback starts if it is ready and can be opened. Otherwise start on Original and retain Instrumental for the next ready load. An instrumental that becomes ready mid-song enables manual selection. Selecting Original while fallback Original is already playing sets Original as the preference.
- **VOC05** The server accepts a selection for the current playing or paused load. Each request carries its play token. A switch in progress returns Busy to a competing request. The actor publishes the confirmed choice to all connected clients and includes it on reconnect. A skip or restart discards results for the old generation.
- **VOC06** The player switches audio in the same mpv process. It preserves position, pause state, video and the selected subtitles. A failed switch reports the error to the requester and keeps the previous selection. This covers embedded subtitles and any external subtitle track already loaded in mpv.

## Phase 2 library-wide instrumental preparation

- **VOC07** After a catalog update, reconcile instrumental status and fill the single worker slot from the current song, then pending songs in playback order, then the remaining songs in ascending library order. Keep working on the active song when priorities change. Share repeated requests for the same source. New downloads and newly scanned songs join the same sweep.
- **VOC08** Restore cached audio after restart and reuse it when a song is renamed on the same filesystem. A replaced source gets a new result. Remove retired results after a catalog update and remove incomplete staging files at startup. Recheck the opened source before publishing, and accept reconciliation results only for the latest catalog revision. Both phone views use the same status and allow Add while preparation waits.
- **VOC09** Keep existing instrumentals when the cache fills. Bound the staged output by the free cache budget and wait for space after a catalog update or host Rescan. Retry a timed-out or temporarily unavailable operation once after a short backoff. Keep other preparation failures visible for that source until the host chooses Rescan. Original playback proceeds during preparation, reconciliation and failure.

## Phase 3 host seek

- **SEEK01** Show a Seek slider with elapsed time and duration in the host's playback controls when the current MP4 is playing or paused and the engine has reported a positive duration. Support pointer and keyboard input. Restore the current position and range when the host reconnects.
- **SEEK02** Accept an absolute position in whole milliseconds from zero up to, but excluding, the confirmed duration. Require host authority and the current load token. Restart and skip invalidate the old token. A repeated command ID must issue at most one seek. The worker checks the desired and active load before seeking.
- **SEEK03** Keep the phase and queue intact while seeking. Publish the position received from the player through the existing shared playback updates. Send playback seek failures privately to the requesting connection.
- **Acceptance.** Check permissions, loading and unknown duration, out-of-range positions, duplicate requests, stale loads, confirmed position on both roles, and the restored range on reconnect. Exercise forward and backward seeking with headless mpv and verify the host control and guest position in Chromium.


## Phase 3 shared pitch and tempo

- **TUNE01** Show independent pitch and tempo controls in the guest Queue and host player while a song is playing or paused. Both roles can adjust the shared playback. Accept whole semitones from -6 through +6 and whole tempo percentages from 75 through 125. Zero semitones and 100% tempo are neutral. At neutral settings the player must bypass pitch shifting and time stretching.
- **TUNE02** Bind each intent to the current play token, validate the range and phase on the server, serialize requests and publish only confirmed settings to all connections. Duplicate command IDs cannot issue a second change. A failed change restores the last confirmed setting and informs the requesting connection. If the engine cannot restore it, use the existing playback error recovery. A stale result cannot affect a replacement load.
- **TUNE03** Changing pitch must preserve the tempo, and changing tempo must preserve pitch. Preserve the current song, position, phase and queue. The session remembers the last confirmed pitch and tempo independently for each song, including a reset to neutral. Restore them while the new load is paused, before playback resumes, including on Restart. Settings are session-only and start neutral after a server restart. Migrate them on successful host rename, remove them on deletion or catalog removal, and invalidate them when the opened source media has a different identity or version. If restoration fails, attempt neutral playback and remember the confirmed neutral settings. Use the existing playback error recovery if that also fails.
- **Acceptance.** Exercise both roles, bounds, loading, paused playback, independent changes, contention, replay, reconnect, failure and stale callbacks. Check neutral audio processing, mid-song adjustments, audio track switching, and video and subtitle timing against mpv. For remembered settings, exercise replay, restart, separate songs, neutral reset, failed and stale changes, rename, deletion, replacement, and confirmation before playback.


## Phase 3 automatic loudness leveling

- **LOUD01** Enable automatic loudness leveling at session startup. The local host may bypass or re-enable it at any time, including while idle. Restore the preference when a host reconnects. Reject guest requests on the server. Preserve the independent shared volume, pitch and tempo controls and the playback queue.
- **LOUD02** Analyze the primary Original audio and each available Instrumental FLAC offline using FFmpeg. One background analysis runs at a time. After the active job, prioritize the current song, pending songs in playback order and the remaining library. Measure integrated LUFS, true peak and loudness range. Cache raw short-term and whole-track measurements for each opened source and audio variant during the running server session. Regenerate the envelope from those measurements when the host changes settings without rerunning FFmpeg. Reuse matching source versions on a catalog update, retire removed entries from the visible results and discard stale results. A source version change requires new measurements. Keep a matching active envelope during a catalog recheck, and reanalyze a mismatched source when it is loaded. FFmpeg failures and timeouts leave the song playable.
- **LOUD03** Use the approved smoothed envelope. Sample short-term loudness once per second, default to −18 LUFS, bound gain to −12/+6 dB and assign zero gain to windows below −45 LUFS before smoothing across three seconds on either side. Use the host-selected parameters from LOUD06. Interpolate between consecutive gain points in media time. Apply an oversampled limiter with a default −2 dBTP ceiling, automatic makeup gain disabled and latency compensation enabled. Preserve the independent pitch filter. Bypass the leveling filters when disabled or when suitable analysis is unavailable. An Original stream other than the analyzed primary audio remains unprocessed.
- **LOUD04** Apply the matching envelope to the current load when it becomes available. On restart or a switch between Original and Instrumental, use the matching source version and audio variant. A seek uses the gains at the new media position. Keep playback phase, position and shared volume intact. Ignore stale generation results. If the engine rejects the leveling filter, attempt to restore playback with the pitch filter alone and report the failure in logs.
- **LOUD05** Host Library shows the analysis status and integrated LUFS for each eligible audio variant. The host player shows whether leveling is enabled and whether the current player has confirmed it is active. When measured, show the current variant's integrated LUFS, true peak and loudness range. Analysis and bypass frames are host-only.
- **LOUD06** Beneath the host toggle, provide Advanced normalization settings with the requested shared-variant help text. Use sliders, numeric values and −/+ buttons for target −24 to −12 LUFS (default −18), maximum boost 0–12 dB (default 6), maximum reduction 0–24 dB (default 12), quiet threshold −60 to −30 LUFS (default −45), and true peak ceiling −6 to −1 dBTP (default −2), all in 0.5 increments. Smoothing ranges from 1 to 21 seconds in two-second increments (default 7). Reset all restores these defaults. Apply changes live, synchronize host tabs and reject guests. Persist parameters atomically across restarts in the private library settings; the bypass stays session-only. Original and Instrumental use the same parameters with independently measured envelopes.
- **Acceptance.** Cover the gain limits, quiet windows, smoothing, strict protocol shape, permissions, queue priority, stale results, source matching, reconnect and audio variant switching. Exercise FFmpeg analysis, pitch, tempo, seek, bypass and end of playback with headless mpv, plus the host controls and guest isolation in Chromium.


## Phase 3 live video timing

- **SYNC01** Show Earlier, Later and Reset controls in the host player and guest Queue while the current song is playing or paused. Each step moves video 50 ms relative to audio, between 2000 ms earlier and 2000 ms later. Reset restores zero. Both roles may adjust the shared setting.
- **SYNC02** Bind the request to the current play token and enforce the approved bounds and step on the server. Serialize with pitch and tempo adjustments, publish only the player-confirmed value, and retain the previous setting on failure. Repeated command IDs and stale results follow TUNE02. Preserve position, phase, queue, audio selection, pitch, tempo and independent loudness leveling.
- **SYNC03** Remember the confirmed offset per song, including across server restarts, and apply it before playback starts. Store nonzero offsets and source identity in an atomically replaced private file in the library root. Reset removes the saved offset. Follow TUNE03 for rename, deletion, catalog removal, replacement and restoration failure. Pitch and tempo remain session-only. A settings storage failure is logged and playback remains available.
- **Acceptance.** Check both roles, bounds, loading, paused playback, replay, reconnect, contention, stale callbacks, failure, restart and source changes. Exercise mpv with live adjustments, audio switching and neutral reset. Check both browser views and physical A/V and lyric timing.

## Phase 3 shared subtitle selection

- **SUB01** Show a Subtitles selector in the guest Queue and host player during playing or paused playback when mpv reports subtitle tracks. Offer Off and every available track, using its title, language or track number as the label. Both roles may select the shared track. The initial selection follows mpv's default if the song has no saved choice. Offer embedded creator captions and the local tracks described in SUB04.
- **SUB02** Validate the current play token, phase and available track ID on the actor. Serialize selection with the existing tuning requests and publish the player-confirmed choice to all connections, including reconnecting tabs. Restore the previous selection on failure and notify the requester. Duplicate command IDs and stale callbacks follow TUNE02. Keep position, phase, queue, audio selection and other tuning intact.
- **SUB03** Remember explicit confirmed choices, including Off, per song across server restarts. Restore the choice before playback resumes. Follow SYNC03 for source identity, atomic private storage, rename, deletion, catalog removal and replacement. Retire an unavailable saved track and continue with the player's default. For local tracks, resolve the saved file version to its current engine track ID. A storage failure is logged and playback remains available.
- **SUB04** At each load, discover same-folder, same-stem UTF-8 `.srt`, `.vtt`, `.ass`, `.ssa` and `.lrc` files, with the optional language suffix and ownership rules of LIB06. Open regular files by contained descriptor, bound discovery to 32 candidates and each file to 1 MiB, and require timed text before offering a player-confirmed track. Label local and embedded sources. Skip invalid, inaccessible and ambiguous companions with a correlated log. Host rename and delete include LRC companions. Text tracks use a consistent large white font with dark outline and shadow on the TV. The container includes Noto CJK fonts for offline glyph coverage.
- **SUB05** Both roles can move the selected track's lyrics earlier or later by 50 ms per step, from −2000 to +2000 ms, and reset to zero. Display the confirmed offset in the guest Queue and host player. Hide timing controls when subtitles are Off or no track is available. Validate the generation and selected track ID, serialize with tuning, and preserve the previous selection and timing on failure. Restore individual track offsets across restart, using the source version of the video and the identity of the embedded or local track. Switching tracks restores their own timing, and a replaced or removed file retires its setting. The controls adjust subtitle timing independently of video and audio timing.
- **Acceptance.** Check both roles, invalid and stale selections, loading, paused playback, replay, private failure, reconnect, source changes, and saved Off and track choices. Exercise headless mpv with two embedded tracks and both browser views, including a server restart and a song without subtitles. Exercise local timed files, invalid and ambiguous companions, rename and deletion, changed track IDs, replaced lyric files, per-track timing, stale track requests, switching, reset and offline restoration.

## Phase 3 synchronized lyric retrieval

- **LYR01** Both roles may explicitly request Find lyrics for the current playing or paused song from the guest Queue or host player, even when no subtitle tracks are available. Show the search terms derived from the song title and allow the requester to refine them. The server performs the lookup only on request.
- **LYR02** Show synchronized LRCLIB candidates with title, artist, album and duration, alongside the current media duration when available. Require a candidate choice for every lookup because similar durations do not establish a matching arrangement. Exclude plain-text-only, instrumental and invalid timed lyric records. Use the stable [LRCLIB v1 search API](https://lrclib.net/docs#search-for-lyrics-records).
- **LYR03** Save a chosen candidate atomically, offer it in the existing shared Subtitles selector with its provider identity and immediately request its activation on the TV. The candidate choice overrides the previous selection, including Off, once the player confirms activation. On failure preserve the prior confirmed selection and report the outcome. Restore the cached track and its confirmed lyric offset offline across restarts.
- **LYR04** Bound query length, response size, candidate count, request duration and concurrent work. Identify the application to the provider and respect its Retry-After response. Share identical in-flight lookups, show the requester search and save progress, and report no matching synchronized lyrics, unavailable service, rate limit, invalid response and failed installation with the option to retry. Playback and queue continue during all retrieval outcomes.
- **LYR05** Bind candidate results to the requesting client, the song source version and the active play token. Serialize cache installation with library mutations, and validate source identity before installing. A stale result cannot change a later playback generation. Preserve user-owned local tracks and existing usable cache entries on failure. Retrieved tracks follow the existing source-version, rename, deletion and replacement lifecycle. Confirm attachment through the player before publishing a shared track list.
- **Acceptance.** Cover authorization, strict input, no available tracks, Unicode search, ambiguous recordings, missing synchronized lyrics, timeouts, rate limits, malformed and oversized responses, concurrent and replayed requests, skip or replacement during lookup, installation and attachment failure, rename and deletion, offline cached playback, remembered selection and timing, both phone views and reconnect. Use deterministic provider fixtures and exercise the real player during playing and paused playback.
