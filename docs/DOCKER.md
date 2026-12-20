# Run karaoke with Docker Compose

This deployment targets x86-64 Linux with rootful Docker Engine and Compose, a Wayland desktop session, and a PulseAudio-compatible sound socket such as PipeWire's. Run it on the computer connected to the TV. Build or load the image before taking the machine offline.

## Set up the host once

From the repository, copy the example and edit `.env` with the library path, host LAN IPv4 address, and desktop session details.

```bash
cp deploy/docker/example.env .env
ip -br -4 addr
id -u
id -g
printenv XDG_RUNTIME_DIR WAYLAND_DISPLAY
```

Use the host IP on the network the phones will join. Set `KARAOKE_LIBRARY_ROOT` to the absolute path of the folder with your MP4s. Use the desktop session's UID, GID, runtime directory and Wayland display for `KARAOKE_UID`, `KARAOKE_GID`, `KARAOKE_RUNTIME_DIR` and `KARAOKE_WAYLAND_DISPLAY`. The song directory is a writable bind mount. The configured UID and GID need write access at the library root to install downloads and at songs' parent directories to rename songs and companion subtitles. The Wayland and PulseAudio sockets are read-only bind mounts. Playback uses mpv's software Wayland output and PulseAudio output.

If the native karaoke server is running, stop it before using the default ports. `KARAOKE_GUEST_PORT` and `KARAOKE_HOST_PORT` can select alternate ports. The internal relay uses host loopback port `18787`.

## Build once, run offline

```bash
docker compose build karaoke
docker compose up --no-build
```

If your Docker installation requires administrator access, run these commands as `sudo docker compose …`. The `.env` file still supplies the desktop user's UID and GID to the containers. The build needs internet to retrieve the base images, Debian packages, locked Cargo dependencies and pinned yt-dlp artifact. Once `karaoke:local` exists, Compose uses the local image. To move the built image between hosts, use `docker save -o karaoke.tar karaoke:local` on the builder and `docker load -i karaoke.tar` on the target.

Compose enables YouTube search and downloads with the packaged yt-dlp, Node.js and FFmpeg. Search and downloads need internet access from the karaoke container. Startup and local playback work offline. See [Phase 2 Compose download checks](manual-checks.md#phase-2-compose-download-check).

When the server starts with a LAN guest origin, mpv opens a fullscreen idle screen with a large join QR and the private session invitation URL. The same screen returns after the last playable song finishes or is skipped. Set `KARAOKE_MPV_SCREEN` in `.env` to the TV output name (for example `HDMI-A-1`) to direct both idle and song playback to it.

At startup, Compose prints **Guest join URL**, **TV display**, and a scannable QR in the terminal. The QR uses the LAN address and guest port from `.env` and a fresh random invitation for this server session. The printed TV link provides a browser-based display if mpv cannot open the TV, and phones can also open the complete printed invitation link, including its fragment. Opening the LAN origin alone displays a join prompt for new guests. Admitted browsers reconnect using their stored participant token. A restart requires a new invitation. Keep the invitation and startup banner private to the participants. The TV link defaults to `http://127.0.0.1:8788/tv`. With detached startup, retrieve the banner with `docker compose logs --no-log-prefix karaoke`. Set `KARAOKE_STARTUP_QR=false` in `.env` to disable the terminal banner.

With the default ports and the example LAN address, check the running deployment from the host with:

```bash
sh deploy/docker/check.sh http://192.168.1.20:8787 http://127.0.0.1:8788
```

Use the actual guest origin from `.env`. The check verifies the LAN Host page, protected catalog, local TV routes and loopback port isolation. On each admitted phone, open **Session → Open Host Controls** to manage the shared queue and library. Use **Return to Guest mode** to return with the same singer identity. Direct LAN Host bookmarks use `/host`; new browsers need the current invitation. The existing local control and TV bookmarks continue to work on the TV computer. Everyone with the private invitation can administer the session, so share it with trusted participants. The LAN uses HTTP on the trusted household network. Complete the [offline TV and two-phone checklist](manual-checks.md#offline-tv-and-two-phones) starting at the fullscreen idle screen step. Verify this with UFW enabled and without adding a guest-port allow rule, so the check covers the deployment goal. Stop the stack with `docker compose down`.

## Enable offline instrumental preparation

### Mel-Band Roformer (preferred on CUDA)

Use `compose.instrumentals.roformer.yaml` with the base Compose file for the instrumental model selected in the listening study. It requires an NVIDIA GPU accessible to the container. On the reference RTX 3050 Ti Laptop GPU, separation took approximately 84–88 seconds for songs of 253–268 seconds and PyTorch reserved up to 3,084 MiB. The helper retains the source video timeline, processes float32 stereo audio at 44.1 kHz and stores 24-bit FLAC. It uses the study's CUDA autocast, overlap 4 and batch size 1 settings. The existing ten-minute job deadline still applies.

Create an existing model directory outside the library, and place these two files in it. The container mounts it read-only. The checkpoint is supplied by the operator because its repository does not specify redistribution terms.

| File | SHA-256 |
|---|---|
| `mel_band_roformer_instrumental_becruily.ckpt` | `a8da6632a1c25efb1c9be783ce9ea367d226d4b918cd6c3717c8b1d7a396041d` |
| `config_mel_band_roformer_instrumental_becruily.yaml` | `a222235643d329817a1123d82d8eb38392d919e90ed597e053de49c092d3b442` |

Both verified files from the local listening study are in `target/separation-quality-study/models/`. Alternatively obtain the checkpoint from [Becruily's model repository](https://huggingface.co/becruily/mel-band-roformer-instrumental/tree/1bbef42) and the matching named YAML from the [Audio Separator model-configs release](https://github.com/nomadkaraoke/python-audio-separator/releases/tag/model-configs). Verify both digests before use. Set `KARAOKE_ROFORMER_MODEL_DIR` and `KARAOKE_SEPARATOR_CACHE_DIR` in `.env` to their absolute host paths. Use a writable cache directory for the container UID/GID. Keep the internet available for the image build, then start the stack with this configuration when playback is idle.

```bash
docker compose -f compose.yaml -f compose.instrumentals.roformer.yaml up -d --build
```

Use the same Compose arguments for future starts and restarts. Verify CUDA and the local assets in the running container with:

```bash
docker compose -f compose.yaml -f compose.instrumentals.roformer.yaml exec -T karaoke \
  /usr/local/bin/karaoke-roformer --check
```

The helper checks both hashes and loads the model locally during readiness checks. Missing assets, a failed check, or unavailable CUDA leave instrumental preparation unavailable. The helper cannot download models during preparation. Its cache key differs from HTDemucs, so the first scan retires obsolete cached instrumentals and prepares the library with the selected model. For CPU deployments, use the HTDemucs preset below.

### HTDemucs (CUDA or CPU)

Plain `docker compose up -d --build` uses `compose.yaml` and builds `karaoke:local`. That image leaves instrumental preparation disabled. Include `compose.instrumentals.yaml` to build `karaoke:instrumentals` with the Demucs runtime, the pinned HTDemucs checkpoint and the separator helper.

The instrumental build defaults to CUDA 12.6 and requests GPU access. Use Docker Compose with `gpus` support and a Docker Engine configured for the NVIDIA Container Toolkit. Create a writable cache directory outside the song library and set `KARAOKE_SEPARATOR_CACHE_DIR` in `.env` to its absolute host path. The configured container UID and GID need write access there. Run the combined configuration when playback is idle. Compose replaces the karaoke container, which resets the live queue. Keep the host's internet connection on for the build and the phone and TV walkthrough.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml up -d --build
```

This command builds `karaoke:instrumentals` for the karaoke service and both guest relays, including on a fresh host.

Use the same `-f` arguments for later starts and restarts. To confirm the running container can see the GPU, run the command below. The CUDA build disables instrumental preparation if PyTorch cannot access CUDA.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml exec -T karaoke \
  /opt/karaoke-demucs/bin/python -c 'import torch; print(torch.cuda.get_device_name())'
```

For an explicit CPU deployment, include the CPU override after the instrumental file when building, starting or restarting. The CPU preset uses four math threads at lower scheduling priority than playback.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml -f compose.instrumentals.cpu.yaml up -d --build
```

The [phone and TV walkthrough](manual-checks.md#phase-2-instrumental-preparation-on-the-tv-and-phone) checks the running deployment.

The worker starts preparing the library on startup and gives the current and queued songs first chance at the next open slot. To set a different FLAC storage budget, specify `KARAOKE_SEPARATOR_CACHE_BYTES` in `.env`. The default is 2 GiB. Allow up to 1 GiB more for the helper’s temporary PCM files while a job runs. The cache retains ready tracks when the limit is reached. Host **Rescan** retries failed songs and checks whether space has opened. The first scan after a model or settings change retires the previous model's cached results.

## Logs

`docker compose logs --since 10m --tail 200 karaoke guest-socket guest-publish` shows recent activity from the server and both relay services. The startup banner goes to stdout and the server's `tracing` events go to stderr. Compose includes both streams. In listener events, `origin` is the browser address and `bind_address` is the socket the server opened. The guest bind address of `127.0.0.1:18787` is the internal relay target.

- Use INFO for startup and shutdown, library scan totals, and download start and finish. Use WARN for recoverable problems such as a failed song or scan, and ERROR when the service cannot start or continue.
- Keep command outcomes and connection details at DEBUG for troubleshooting. Include stable IDs and the revision where applicable so a queue incident can be traced across the actor and player. Leave tokens, raw WebSocket payloads, and download URL query strings out of logs. Review filenames and LAN addresses before sharing logs. Remove the private invitation URL and startup QR from any shared log excerpt.
- For a long-running deployment, configure Docker log rotation so logs have a bounded disk footprint. Collect the relevant time window from the server and relays when reporting a join or playback failure.

## Network layout

The karaoke process uses the host network namespace. The local Host listener binds directly to host loopback, and the LAN-facing listener binds to internal loopback port 18787. A relay carries connections from Docker's published LAN port to that listener over a private Unix socket shared between the two relay services. Both Guest and authenticated Host mode use the published LAN origin under [D1](adr/0015-session-invitation-authority.md). The LAN WebSocket endpoints are `/ws` for Guest and `/host/ws` for Host. The latter requires an existing participant token to grant Host. The Compose file publishes only the LAN port on the configured LAN address. Keep the local Host listener outside the relay so the TV and diagnostics stay local. Existing Compose environment variable names and port defaults are retained.

## Remembered video timing

Video timing offsets are stored in `.karaoke-video-timing-v1` in the mounted song library. The existing writable `/songs` bind mount preserves the settings across container replacements. Back up this file with the library if you want to retain the adjustments. The server logs errors when the settings cannot be saved.
