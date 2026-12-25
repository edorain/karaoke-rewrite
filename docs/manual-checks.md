# Phase 1 manual checks

## Linux player smoke test

Run from the project directory on an x86-64 Linux host with mpv and FFmpeg available. The test generates a short MP4 and uses null outputs while it checks replacement loading, EOF, and subprocess cleanup.

```bash
cargo test --locked -p karaoke-server real_mpv_plays_checked_mp4_to_headless_eof -- --ignored
```

For a TV check, attach the display, open the desktop session, and start the server.

```bash
KARAOKE_LIBRARY_ROOT="/path/to/songs" cargo run --locked -p karaoke-server
```

The default executable is `mpv`. Set `KARAOKE_MPV_BIN` to override it, `KARAOKE_MPV_SCREEN` to choose a fullscreen output by name, or `KARAOKE_VOLUME` to set a startup percentage from 0 to 100. Set `KARAOKE_MPV_HEADLESS=true` to use null outputs. The same keys work in the configuration file.

Open `http://127.0.0.1:8788/tv` and select **Join on this computer**. Once the status reads Live, enter a singer name, search the library and add a song. The host page at `http://127.0.0.1:8788/` adds rescan and pending queue controls.

- Verify that the video opens fullscreen on the expected display and audio goes to the TV.
- Add a second song and check Up next and the pending queue. Try Pause, Resume, Restart, Skip and Volume. Check the page in a second tab while playback changes, and reload it to check that the singer name is retained.
- With the fullscreen video focused, press Enter. Check that the next song starts once and the phones agree on the new order. Press Enter on the last song and check that the TV returns to the QR screen.
- While a song is loading, end its mpv process using the desktop process viewer. Check that the server logs the affected generation and advances exactly once.
- Let the last song finish. Check that the session becomes idle. Stop the server and check that its mpv process exits.

## Offline TV and two phones

Keep the local Wi-Fi running and disconnect its internet uplink. Connect both phones to that Wi-Fi and disable cellular data. Start the host with a local folder containing at least three MP4 videos. Substitute the host's LAN address below.

```bash
KARAOKE_GUEST_BIND="192.168.1.20:8787" \
KARAOKE_LIBRARY_ROOT="/path/to/songs" \
cargo run --locked --offline -p karaoke-server
```

Set `KARAOKE_MPV_SCREEN` at launch if mpv needs an explicit output. Confirm the fullscreen idle screen opens automatically on the TV with no browser interaction. Open `http://127.0.0.1:8788/` on the host for playback controls. The **Open TV display** link remains available for the browser view, including the incoming title and singer during loading.

1. Confirm the idle screen shows the private session URL and a scannable QR. Open the LAN origin directly in a fresh browser and confirm it requests an invitation. Scan the QR on both phones, check that the invitation fragment disappears, give them distinct singer names, and search for local songs.
2. Queue at least three songs across the phones. Check that both see the same order and singer names, and that a rename updates existing requests. Check the incoming title and singer during loading, fullscreen video placement, and audio from the TV.
3. On a phone, try pause, resume, restart, volume and skip. Open a second tab on one phone and check that both tabs update. Close one tab, then disconnect that phone from Wi-Fi during playback. Reconnect and check that the singer name, current song, and queue match the other phone.
4. With at least two pending songs, open **your name ⌄ → Show Host controls** on one phone and reorder them. Verify the other phone sees the order and the singer identity stays the same. Open Host mode on the second phone too, then return both to Guest mode and confirm their original names and queue ownership. Use the local host controls to skip. Check that the new head plays once. Let the queue finish and confirm that the TV returns to the QR screen automatically. Queue another song, skip it, and confirm the QR returns again. Stop the server and confirm that the idle window closes. Restart and check that the old invitation link and saved identity require a new scan.

## Phase 2 native download check

Use a writable native library, Node.js 22 or newer, and FFmpeg with `ffprobe` on PATH. Obtain the pinned Unix yt-dlp executable and verify its digest from [ADR 0012](adr/0012-download-tool.md). Set `KARAOKE_YT_DLP_BIN` to its executable path. The server checks its version before showing the download form.

```bash
KARAOKE_LIBRARY_ROOT="/path/to/writable/songs" \
KARAOKE_YT_DLP_BIN="/path/to/verified/yt-dlp" \
cargo run --locked -p karaoke-server
```

From a guest connection, paste a single YouTube video link while a local song plays. The starter format is a single MP4 containing video and audio. A successful download appears in the library and can be added to the queue. Try requesting the same link from two guest sessions, cancelling from the host screen and reconnecting a guest. Use the native launch with the configured yt-dlp adapter for this check.

## Phase 2 Compose download check

Rebuild and start the stack using the [Compose instructions](DOCKER.md#build-once-run-offline). Run the packaging smoke test in the karaoke container as the configured user. It verifies the yt-dlp digest and version, the Node.js runtime, and local creation, probing and headless playback of a captioned MP4.

```bash
docker compose exec -T karaoke sh -s < deploy/docker/check-downloader.sh
```

1. Start a local song on the attached TV. From a guest phone, request a YouTube video known to have creator captions, with **Include creator captions when available** selected.
2. Check that the local song continues, the guest sees a successful download outcome and the new MP4 appears in the library. Queue the new song and check video, TV audio and visible captions.
3. Stop the stack and disconnect the internet uplink while keeping local Wi-Fi running. Start with `docker compose up --no-build`, join from the guest phone and play a local song. Check the QR screen, video and audio.

## Phase 2 guest phone preview

Use the offline TV and two-phone launch above. Scan the TV QR on both phones to open the guest layout. The `/preview` alias uses the same session and singer identity on each phone.

- Confirm the Karaoke brand and live indicator are visible while idle and give way to the compact player after queuing a song. Switch among Library, Queue, YouTube and Profile and scroll the library. Confirm the current song, Pause or Resume and Skip stay reachable in the sticky header. Queue long song titles and check that the current title stays still and the Up Next title scrolls only if it overflows. Enable reduced motion and check that both titles stay still. Tap the track summary to open Queue and find the full current title and elapsed time. Use Restart and Volume from Queue, and rename a singer from Profile while they have a pending request. Confirm the Karaoke header returns when the last song ends.
- With the phone keyboard open, use Library search and the name form on Profile. Try portrait and landscape. Check that the last row or form action can scroll clear of the player and navigation. Reload on a secondary screen, then disconnect and reconnect one phone during playback. Confirm the screen, singer name, current song and queue match expectations.
- Check that a guest can move, remove and clear any pending song, and that the TV link still works from the loopback page. With downloads disabled, the YouTube screen reports that they are unavailable. On a host configured for native downloads, also try search and a pasted link with quality and captions selected.

The browser regression runs on Linux with Chromium, Node.js, mpv and FFmpeg (including ffprobe). It launches the actual server on loopback with temporary media, headless playback and a local YouTube fixture.

```bash
cargo build --locked -p karaoke-server
node crates/karaoke-server/tests/phone-preview.mjs
```

## Phase 2 host controls

On an admitted LAN device, use **your name ⌄ → Show Host controls** or open `/host` at the LAN origin. On the TV computer, open `http://127.0.0.1:8788/` to exercise the local Host and TV bookmarks. Local bookmarks to `/admin-preview` redirect here.

1. From the local Host page, select **Open TV display** and join from the TV QR on a phone. Queue several songs from the phone. Check that the host controls show the same current song, upcoming song and pending queue.
2. Reorder two pending entries, remove one, and try Pause, Resume, Restart, Skip and Volume. Confirm the phone reflects each change. Find a song through the Library controls and rescan after adding one local file.
3. With at least three pending entries, drag a handle to the top half of the first row, then to the bottom half of the last row. Check the insertion indicator and confirm the new order on the phone, including Up Next. Cancel a drag with Escape, then start another while a guest adds or removes a request. Confirm that the cancelled gestures leave the remaining order intact. Try the Up and Down buttons with the keyboard.
4. On a native setup with downloads enabled, request a download from the guest and cancel it from the host's active jobs. Check that the guest receives the cancellation and playback continues.

## Automated release checks

`just check` includes the two-guest scenario. It needs local loopback sockets. Run the slower checks with the tools listed in [DEPENDENCIES.md](DEPENDENCIES.md).

```bash
just check-slow
cargo nextest run --workspace --all-features --run-ignored only
cargo deny --manifest-path fuzz/Cargo.toml check
cargo +nightly fuzz run protocol fuzz/corpus/protocol fuzz/seeds/protocol -- -seed=1 -max_total_time=60
cargo +nightly fuzz run filename fuzz/corpus/filename fuzz/seeds/filename -- -seed=2 -max_total_time=60
```

Create the writable `fuzz/corpus/protocol` and `fuzz/corpus/filename` directories before the fuzz runs. The separate fuzz workspace keeps the sanitizer toolchain and libFuzzer out of the application dependency graph.

## Phase 2 shared audio selection

1. Start the native server with a configured separator and a library MP4 with a known audio offset and lyric track. Open the host page and two guest sessions.
2. Add the song from a guest session. Confirm it plays Original while preparation runs. When Instrumental becomes available, leave it untouched and verify Original continues.
3. Select Instrumental from one guest while the song plays. Verify the video and lyrics continue at the same point and both other views show Instrumental. Pause, switch to Original from the host, and confirm playback remains paused at the same position.
4. Reconnect the second guest and confirm its selection matches the player. Select Instrumental again, then restart and confirm the new load starts on Instrumental. Skip to an unprepared song, then to another ready song, and confirm that the first plays Original and the second starts on Instrumental. On an unprepared song, explicitly select Original and confirm the next ready song starts on Original. Repeat Skip while a manual switch is in progress to check that the old switch cannot affect the new load.

## Phase 2 instrumental preparation on the TV and phone

Leave the internet and LAN Wi-Fi on. Offline startup, preparation and cache reuse already have a separate headless check with container networking disabled. This walkthrough checks the physical playback and controls.

Run `python3 deploy/docker/check-instrumentals.py` to verify that each Compose preset builds the image used by all three services and that the instrumental presets select the expected backend. Keep the same Compose files for each step of the walkthrough, including the CPU override if you use it.

For the preferred CUDA Roformer preset, run `python3 deploy/docker/check-roformer.py` and use `compose.instrumentals.roformer.yaml` in place of `compose.instrumentals.yaml` for every step below. Verify the local model hashes and availability with the helper's `--check` as described in [the Roformer setup](DOCKER.md#mel-band-roformer-preferred-on-cuda).

1. Start the [instrumental Compose build](DOCKER.md#enable-offline-instrumental-preparation). Join on one guest phone and open the host controls on the TV computer. Use local songs, including one with lyrics and clearly audible vocals. If Library says **Instrumental preparation is unavailable on this host**, check that the stack started with both Compose files.
2. Queue the song from the phone while its instrumental is pending or preparing, if the cache is fresh. Confirm Original plays on the TV while the worker runs. Check for stuttering and audio dropouts while this song or another song is preparing.
3. When Library shows **Instrumental ready**, open Queue on the phone and select **Instrumental** during playback. Replay the song if preparation took longer than playback. Check that the vocals drop, the video and lyrics keep their place, and the host Queue shows the same selection. Switch back to **Original** and check that the vocals return. This switch test also works with an already prepared song.
4. For a cache check, wait for **Instrumental ready**, then run `docker compose -f compose.yaml -f compose.instrumentals.yaml restart karaoke` when playback is idle. Reopen Library and confirm the song returns to **Instrumental ready** without going through **Preparing instrumental** again.
5. If checking file changes, use a disposable test library. Rename a ready song, replace another source and rescan, then delete an unused ready song. Confirm the rename keeps its result, the replacement is prepared again, and deleting the unused song frees its cached space.

## Phase 3 host seek on the attached TV

Run the headless engine check with `cargo test --locked -p karaoke-server real_mpv_seek_reports_forward_and_backward_positions_while_paused -- --ignored`.

Play a local MP4 from the host's Queue. Drag Seek forward while it plays, then pause and use the arrow keys to seek backward. Check that the TV and guest elapsed time follow the new position, that the TV stays paused, and that the next queued song stays in place. Reload the host page and check that the range and position return. Restart or skip and check that the slider follows the new load.


## Playback settings and queue keyboard navigation

1. With a song playing and two pending requests, open guest Queue on a small phone. Confirm the current song, Restart and Volume are available and the pending list starts close below them. Open Playback settings, try pitch, tempo and timing, then close it. Repeat with lyrics and instrumental audio available.
2. Open host controls on a short desktop window. Confirm Pause and Resume are readable at rest and on hover. Open Playback settings and Advanced normalization settings. Scroll to the Library and Queue, including while a download result is visible, and confirm the sticky transport stays accessible.
3. Use the keyboard to focus a pending row's Down or Up button and press Enter. Confirm focus remains on that entry's available move button. Edit the queue from another tab and confirm focus follows the entry or moves to an available adjacent control when it is removed.
4. Switch guest pages, press playback buttons, open settings and add or reorder pending songs. Check that the short motion effects remain smooth and the queue order stays synchronized in both views. Enable reduced motion in the device or browser settings and repeat. Confirm the same controls remain available and no new motion plays.

## Phase 3 shared pitch and tempo on the attached TV

Run the [packaged engine probe](adr/0005-playback-engine.md#packaged-pitch-and-tempo-probe) before the walkthrough.

1. Queue a familiar song with lyrics and a prepared instrumental. At Pitch 0 and Tempo 100%, listen to Original and compare it to the same source before the controls were added. Listen for unchanged quality at neutral settings.
2. Change pitch from a guest phone and confirm the host displays the same value and that tempo stays unchanged. Change tempo from the host and confirm the same pitch is retained, lyrics follow the video, and the guest sees the new tempo.
3. Pause, change both controls, and check the TV remains paused at the same position. Resume and switch to Instrumental and back to Original. Check the settings, video and lyrics continue at the expected point.
4. Reset to Pitch 0 and Tempo 100%. Listen for the original sound and timing. Reload either page and check both controls match the shared player. Restart and check the reset settings are retained.
5. Change both settings again, restart the song and confirm that the values and audible settings return. Queue a different song and confirm it starts neutral. Replay the first song and confirm both saved settings. Rename the first song while it is unused, then queue it again and confirm the settings follow the rename. Restart the server and check that settings start neutral.

Run the opt-in startup regression with `cargo test --locked -p karaoke-server real_mpv_confirms_remembered_tuning_before_playback -- --ignored` on a host with mpv, FFmpeg and local IPC.

## Phase 3 automatic loudness leveling

Run `cargo nextest run --workspace --all-features --run-ignored only` to exercise the real FFmpeg and headless mpv regression. The test installs the Original and Instrumental envelopes, changes pitch and tempo, seeks, bypasses and restores leveling, then plays to EOF.

For the attached TV, use a song with a quiet introduction and loud chorus, and a song with a prepared instrumental. Keep the host and a guest page open.

- Confirm Original and Instrumental LUFS measurements appear in host Library as analysis completes. Guest Library has no analysis controls.
- Queue both songs while analysis is running. Confirm playback continues and the host reports active leveling when the matching analysis becomes available.
- Listen for even singing levels, smooth gain transitions, quiet passages without exaggerated noise, and clean loud sections. Compare with the host bypass at the same shared volume.
- While paused and while playing, seek forward and backward, switch audio variants, adjust pitch and tempo and restore neutral settings. Confirm position, video, lyrics and pause state remain synchronized. Change shared volume from the guest and host independently of leveling.
- Disable leveling, reload the host page and advance to the next song. Confirm bypass remains selected. Enable it again and confirm the current available envelope applies. Restart the server at the end of the session and confirm leveling defaults to enabled.
- Open Advanced normalization settings in two host tabs. Change target, gain limits, quiet threshold, peak ceiling and smoothing using the sliders and −/+ buttons during playback and while paused. Confirm both tabs agree and the current audio remains synchronized with video and lyrics. Switch audio variants and listen for independent gain correction with the same settings. Reset all and check the six defaults. Save a nondefault value, restart the server cleanly and confirm its restoration, then reset again.


## Phase 3 live video timing

1. Queue a familiar video with audible and visible beats. On the guest Queue, press Earlier repeatedly and check the video leads the audio. Press Later until it lags. Check the host and a second guest display the same offset.
2. Pause, adjust the offset and resume. Seek, change pitch and tempo, switch Original/Instrumental and toggle normalization. Confirm the selected offset, video, audio and lyrics remain consistent.
3. Restart and replay the song and check its offset is retained. Queue a different song and check its own offset. Reset to zero, replay and confirm the reset is retained. Save a nonzero offset, restart the server, queue the same song and verify the offset is restored. Reset it and repeat to confirm zero survives restart.

## Phase 3 shared subtitle selection

1. Queue an MP4 with multiple embedded subtitle tracks. Open the host player and two guest Queues. Select a different track from one guest and confirm the displayed lyrics and all selectors agree.
2. Pause from the host, select Off, and resume. Confirm video position and audio remain consistent and subtitles disappear. Switch to another track, seek, adjust pitch and tempo, and switch audio variants when an instrumental is available.
3. Restart the song and confirm the selected track returns. Stop the server cleanly, start it again and queue the same song. Verify the selection returns. Repeat with Off selected. Queue a song without embedded or local subtitle tracks and confirm the selector is hidden.
4. In a disposable library, rename an unused song with a saved selection and queue it again. Confirm the selection follows the rename. Replace the source and rescan, then queue it and check that the player's default applies.
5. Supply same-stem local SRT, VTT, ASS/SSA or LRC tracks, including a language-tagged Unicode file, and queue the MP4. Select each source in the guest Queue or host player. Check readability on bright and dark scenes, long lines, Chinese characters and with the join QR visible. Check rendering when baked-in lyrics overlap.
6. Use Earlier, Later and Reset while playing and paused on both phone views. Check that only lyrics shift, that switching tracks restores their own offsets, and that a clean server restart restores a confirmed selection and offset. Add or remove a sidecar, restart playback and confirm the intended remaining track is selected.
7. Rename and delete an unused MP4 with a matching LRC. Verify its companion follows the edit. Replace a selected sidecar between loads and confirm its prior timing is retired. Queue a video with an invalid sidecar and check playback continues.

## Shared TV join QR

1. Open the local `/tv` page fullscreen with a configured LAN guest origin. Scan the idle QR with two phones and open Session on both. Confirm the QR switch shows the idle state and is disabled.
2. Queue two songs. During playback, show the join QR from one phone. Confirm the symbol appears in the top-right of fullscreen mpv, can be scanned by a third phone and shows the configured guest URL. Check the second phone's switch reflects the choice.
3. Pause, resume, restart and advance to the next song while the QR is visible. Confirm audio and subtitles continue normally and the QR remains scannable. Hide the QR from the second phone and check it disappears. Reload a guest page and verify the current preference.
4. Show the QR again and finish or skip the final song. Confirm the idle TV QR returns. Queue another song and confirm its overlay starts hidden.

The opt-in rendering test `rendered_overlay_decodes_to_the_configured_join_url` requires FFmpeg with libass and `zbarimg`; it verifies the generated symbol without the physical display.

## TV room notices

On the attached TV with the join QR shown, join from a new phone and rename it within a few seconds; the welcome card should use the new name. Add two songs from one phone quickly, then one from another phone, and confirm the first card reads "added 2 songs" and the other singer's card follows after about 6 seconds. Check the cards stay in the top-left, clear of the QR and the lyrics, on a bright and a dark video, with a long title and a Chinese title. Skip from a phone and confirm the skip card appears on the next song; Undo should show no card. Let a song of a minute or more reach its last 30 seconds with another song waiting and confirm Up next appears once.

## Phase 3 synchronized lyric retrieval

- Start playback of a song without local or embedded lyrics. On the guest Queue, select Find lyrics, refine the query if needed and choose a synchronized recording. Check the artist, album and duration against the video before selecting Use lyrics.
- Verify that the lyrics appear on the TV, the host and another guest see the selected shared track, and the previously confirmed audio, position and playback phase are retained. Repeat while paused and with an existing subtitle selected.
- Adjust lyric timing, stop the server gracefully, disconnect internet access, restart and replay the same song. Verify the retrieved track and timing are restored.
- Try an unavailable provider, a search with no synchronized match and a song skipped during lookup. Verify the feedback and continued playback. Try a different candidate if the text drifts.
- Rename an unused song with retrieved lyrics and replay it offline. Delete a disposable song and check that the associated cached lyrics are removed.


## Local TV session exit

Use an idle Compose installation on the reference display.

1. Start the stack using the selected Compose preset. Check that the fullscreen idle screen has a centered scannable join QR, scan instructions and an Exit button. The full invitation remains available via the startup terminal and the QR link on the local browser TV page.
2. Click Exit. Check that the desktop returns and `docker compose ps --all` reports all three services exited. Start again with `docker compose up -d`, scan the new invitation and verify that the previous invitation has expired.
3. Press Esc on the idle QR screen and verify the same exit behavior.
4. Start again, join from a phone, queue a song and press Esc while it is playing. Check the confirmation appears, press N, and verify playback continues. Repeat with Esc to cancel. Press Esc again and then Y to end the session. Repeat during paused playback.
5. On the host, use the local browser TV page at `http://127.0.0.1:8788/tv`. Exercise its Exit button and Esc shortcut while idle and during playback. Verify a request from the LAN listener cannot trigger shutdown.
