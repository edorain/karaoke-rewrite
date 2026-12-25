# Simplified installation plan

Implemented in `install.sh`. Target the existing x86-64 Linux Wayland deployment, with Arch as the reference host. Clean-host acceptance is pending.

## User experience

```bash
git clone --branch v0.1.0 https://github.com/edorain/karustoke.git
cd karustoke
./install.sh
```

Example prompts:

```text
Song directory [~/Music/Karaoke]:
LAN address [192.168.1.20]:
TV output (blank for automatic) []:
Vocal separation [1]:
Roformer model directory [~/.local/share/karaoke/roformer-models]:
Instrumental cache directory [~/.cache/karaoke/instrumentals]:
Save settings and start karaoke? [y]:
```

The installer downloads the selected published image, starts the stack and displays the join QR. Development branch checkouts build the selected image locally. Later sessions use `docker compose up -d`, `docker compose down` and `docker compose logs karaoke` from the repository. The existing manual quickstart remains available.

## Slice 1 — base installer

- Use Bash and the existing Compose files. Run as the desktop user, detect whether Docker commands need sudo, and check the local Docker Engine, Compose, Buildx, Wayland and audio sockets.
- If Docker is missing, guide the user through the documented host prerequisites. On Arch, offer to run the package installation and enable Docker after confirmation. Other distributions follow the linked installation instructions.
- Detect UID, GID, session sockets and local IPv4 addresses. Suggest the default-route LAN address and let the user choose another when needed. Offer optional TV output selection.
- Create the chosen library directory if needed. Generate `.env` with absolute paths and Compose-compatible quoting. For existing configuration, keep each saved value without asking and print it, ask only for missing values, and ask again for a saved LAN address that is no longer present or a saved preset that fails its checks. `--reconfigure` asks every question with the saved values as defaults. Preserve custom settings and confirm changes before writing. Validate the candidate configuration before replacing it atomically.
- Build, start and verify the stack using the existing deployment check. Report an actionable error if a prerequisite or startup fails. Leave the configuration available for retry. Ask before restarting an existing running stack.

## Slice 2 — recommended vocal separation

- Default to Mel-Band Roformer on compatible NVIDIA hosts. Detect the GPU, offer guidance for missing NVIDIA drivers or Container Toolkit, and verify container GPU access before the CUDA build. On other hosts, offer HTDemucs CPU or basic playback.
- Offer to download missing Roformer model files directly from their upstream publishers and verify both checksums. Offer HTDemucs CUDA or CPU and Off as alternatives. If Roformer setup fails, let the user retry or explicitly choose an alternative.
- Create the cache directory outside the library. Store the selected Compose override list in `.env` using [`COMPOSE_FILE`](https://docs.docker.com/compose/how-tos/environment-variables/envvars/#compose_file), so subsequent start, stop and log commands automatically use the same preset.

Include both slices in the public installer experience.

## Acceptance checks

- Fresh setup with defaults and a custom library path containing spaces or special characters.
- Multiple LAN interfaces, missing desktop sockets, missing Docker, and Docker requiring sudo.
- Repeat installation preserves custom settings and files. Invalid configuration or a failed build permits retry.
- Each preset resolves the existing service images, mounts and GPU settings correctly. Run scripted installer tests with simulated host commands and real `docker compose config` checks, followed by `just check`.
- Compatible NVIDIA hardware defaults to Roformer. Missing GPU support or model assets produces clear recovery options.
- On a clean reference host, launch karaoke, join from two phones, play a local song, stop and restart offline. Check each available separation preset separately.

## Slice 3 — release packaging (approved 2026-12-21)

Publish x86-64 Linux images to the public GitHub Container Registry package `ghcr.io/edorain/karustoke` for future releases. The original `v0.1.0` images remain at `ghcr.io/edorain/karaoke-rewrite`. Each `vX.Y.Z` source release has four preset-specific image tags. A detached release checkout pulls its matching image, and a branch checkout or `--local-build` builds locally. Keep operator-supplied Roformer weights outside published images. Save the selected image and preset in `.env` for repeat offline starts. Updates are explicit checkouts of a new release tag followed by rerunning the installer. The new package's first publication and anonymous pull require hosted verification.
