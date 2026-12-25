# Installation with Docker Compose

Use an x86-64 Linux computer connected to the TV, with a Wayland desktop and PulseAudio-compatible audio (such as PipeWire). If you already self-host with rootful Docker Engine and Compose, skip to the [quickstart](#quickstart).

**Recommended setup:** Mel-Band Roformer on a CUDA-capable NVIDIA GPU for high-quality instrumental preparation. CPU separation and basic playback are available on other hardware.

From a desktop terminal with Git installed, follow the published release installation steps below to download a prebuilt image and run `./install.sh` for guided setup. It saves the selected preset in `.env`, verifies model downloads and starts karaoke. Rerun it to update an existing installation: it keeps and prints each saved setting and asks only for missing ones. Use `./install.sh --reconfigure` to answer every question again. Use `docker compose up -d` and `docker compose down` for later sessions (prefix with `sudo` if required). The manual build from source follows below.

## Install a published release

Choose a version whose four images have finished publishing to GitHub Container Registry. The published `v0.1.0` images remain at `ghcr.io/edorain/karaoke-rewrite`. Future releases use `ghcr.io/edorain/karustoke`. The example installs `v0.1.0`. For subsequent releases, substitute the published version.

```sh
git clone --branch v0.1.0 https://github.com/edorain/karustoke.git
cd karustoke
./install.sh
```

The installer selects one of `vX.Y.Z-basic`, `vX.Y.Z-demucs-cpu`, `vX.Y.Z-demucs-cuda` or `vX.Y.Z-roformer`. It saves the image reference and release Compose override in `.env`. All three services use the selected image. Once downloaded, ordinary `docker compose up -d` can start the same version offline. Roformer still needs the separately verified upstream model files.

To change versions, stop karaoke while idle, fetch tags, check out the chosen release and rerun the installer:

```sh
docker compose down
git fetch --tags
git switch --detach vX.Y.Z
./install.sh
```

The installer keeps the existing library, settings and selected preset without asking again. To build from the tagged source instead, use `./install.sh --local-build`. Branch checkouts use local builds by default. If a release pull fails, rerun the installer to retry or use the local build option.

### Publish release images

Maintainers publish an unused `vX.Y.Z` Git tag from a reviewed commit. The [release workflow](../.github/workflows/release-images.yml) runs the workspace checks and builds, smoke-tests and publishes the four x86-64 images. Wait for every matrix job to succeed before announcing a release. The repository's GHCR package must be public for anonymous installer pulls. Set its visibility to Public in the package settings on first publication and verify an unauthenticated pull. Keep published version tags fixed and use a new version for subsequent releases.

The Docker build context excludes operator-supplied Roformer checkpoints and configuration. They are downloaded separately by the installer and mounted read-only at runtime.

## Fresh-host installation

1. Log in to the Wayland desktop, connect the TV and confirm that sound works. Connect the host and phones to the same LAN. Keep internet access for the initial image pull or build.
2. Install Git, curl, Docker Engine, Buildx and the Compose plugin. On Arch-based Linux, run:

   ```bash
   sudo pacman -Syu git curl docker docker-buildx docker-compose
   sudo systemctl enable --now docker
   ```

   Other distributions can follow the [Docker Engine](https://docs.docker.com/engine/install/) and [Compose](https://docs.docker.com/compose/install/linux/) instructions.
3. Verify Docker and the desktop sockets from a terminal in the desktop session:

   ```bash
   sudo docker run --rm hello-world
   sudo docker compose version
   test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" && test -S "$XDG_RUNTIME_DIR/pulse/native"
   ```

   The socket check should exit successfully. Continue as your desktop user.

## Quickstart

### Set up the host once

On first installation, clone the repository and create the library and configuration. If you already have the repository, work from its root.

```bash
git clone https://github.com/edorain/karustoke.git
cd karustoke
mkdir -p "$HOME/Music/Karaoke"
cp deploy/docker/example.env .env
ip -br -4 addr
id -u
id -g
printenv XDG_RUNTIME_DIR WAYLAND_DISPLAY
```

Copy some MP4s into the song directory and edit `.env` with these values.

| Variable | Value |
|---|---|
| `KARAOKE_LAN_IP` | Host IPv4 address on the phones' network |
| `KARAOKE_LIBRARY_ROOT` | Absolute path to the song directory |
| `KARAOKE_UID`, `KARAOKE_GID` | Output of `id -u` and `id -g` |
| `KARAOKE_RUNTIME_DIR`, `KARAOKE_WAYLAND_DISPLAY` | Output of `printenv` above, in order |
| `KARAOKE_MPV_SCREEN` | Optional TV output name, e.g. `HDMI-A-1` |

The configured UID and GID need write access to the library and song parent directories for downloads, renames and settings. Playback uses mpv with read-only Wayland and audio socket mounts.

If the native karaoke server is running, stop it before using the default ports. `KARAOKE_GUEST_PORT` and `KARAOKE_HOST_PORT` can select alternate ports. The internal relay uses host loopback port `18787`.

### Build once, run offline

For the recommended full experience, follow the [Roformer setup](#enable-offline-instrumental-preparation) after editing `.env`, then return to [Join and verify](#join-and-verify). For basic playback without vocal separation, run:

```bash
docker compose config --quiet
docker compose build karaoke
docker compose up --no-build
```

Prefix Compose commands with `sudo` if required. The containers use the desktop UID and GID from `.env`. The first build needs internet. To transfer the image to another host, use `docker save -o karaoke.tar karaoke:local` on the builder and `docker load -i karaoke.tar` on the target.

Startup and local playback work offline. YouTube search and downloads need internet. The image includes yt-dlp, Node.js and FFmpeg. See [download checks](manual-checks.md#phase-2-compose-download-check).

### Join and verify

1. Scan the fullscreen TV QR or open the complete **Guest join URL** printed at startup. If mpv cannot open the TV, use `http://127.0.0.1:8788/tv` on the host. The idle screen returns automatically after playback.
2. Open **your name ⌄ → Show Host controls** on an admitted phone to manage the queue and library. **Return to Guest mode** keeps the same singer identity. Direct Host bookmarks use `/host` on the LAN or `http://127.0.0.1:8788/` locally.
3. Keep the invitation private. Every admitted participant can administer the session over the trusted LAN. Browsers reconnect using their stored token, and a restart requires a fresh invitation. For detached startup, retrieve the invitation with `docker compose logs --no-log-prefix karaoke`. Set `KARAOKE_STARTUP_QR=false` to disable the terminal banner.

With the default ports and the example LAN address, check the running deployment from the host with:

```bash
sh deploy/docker/check.sh http://192.168.1.20:8787 http://127.0.0.1:8788
```

Use the actual LAN address and ports from `.env`. Complete the [offline TV and two-phone checklist](manual-checks.md#offline-tv-and-two-phones) from the fullscreen idle step. Verify with UFW enabled and without adding a guest-port allow rule. To end a session from the focused fullscreen TV, click **Exit** or press **Esc** on the idle QR screen. During a song, press **Esc**, then **Y** to confirm or **Esc** or **N** to cancel. The local browser TV page supports the same idle and confirmed-playback exit behavior. The server shuts down and both LAN relays stop when their upstream closes. The desktop returns and all three Compose services remain stopped. Use `docker compose up -d` to start a fresh session or `docker compose down` to remove the stopped containers and network.

## Enable offline instrumental preparation

Mel-Band Roformer is the recommended preset. Use HTDemucs for CPU separation or as an alternative CUDA model.

For NVIDIA GPU preparation, install the driver for your GPU and Linux distribution and verify it with `nvidia-smi`. Install the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html) (on Arch, `sudo pacman -S nvidia-container-toolkit`), then configure rootful Docker:

```bash
sudo nvidia-ctk runtime configure --runtime=docker
sudo systemctl restart docker
sudo docker run --rm --gpus all ubuntu:24.04 nvidia-smi
```

Use the CPU preset below if you want to run without an NVIDIA GPU.

### Mel-Band Roformer (preferred on CUDA)

Requires CUDA. On the reference RTX 3050 Ti Laptop GPU, a four-minute song took about 85 seconds and PyTorch reserved up to 3 GiB. Each job has a ten-minute deadline.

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

The base image leaves instrumental preparation disabled. The HTDemucs override packages the pinned model and defaults to CUDA 12.6 with Compose `gpus` support. Create a writable cache directory outside the library and set `KARAOKE_SEPARATOR_CACHE_DIR` to its absolute path in `.env`. Build online, while idle, because replacing the container resets the queue.

```bash
docker compose -f compose.yaml -f compose.instrumentals.yaml up -d --build
```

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
