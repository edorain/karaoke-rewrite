# Karaoke

A self-hosted karaoke system written in Rust. The host plays local songs on a connected TV, and guests use their phone browsers to browse the library, request songs and follow the shared queue.

Local MP4 playback works offline. YouTube search and downloads require internet access. For the best karaoke experience, we recommend Mel-Band Roformer on an NVIDIA GPU to prepare high-quality instrumental tracks locally.

## Installation

Requires an x86-64 Linux host with Wayland and PulseAudio-compatible audio.

From your desktop terminal, with Git installed:

```sh
git clone https://github.com/edorain/karaoke-rewrite.git
cd karaoke-rewrite
./install.sh
```

The installer guides Docker setup, detects host settings and recommends Roformer when an NVIDIA GPU is available. It also offers HTDemucs and basic playback. Rerun `./install.sh` to change the configuration.

For a published version, check out its `vX.Y.Z` release tag before running the installer. It pulls the corresponding prebuilt image from GitHub Container Registry. The development branch builds locally. See the [release installation guide](docs/DOCKER.md#install-a-published-release).

Prefer manual Docker setup? See the [quickstart](docs/DOCKER.md#quickstart), [fresh-host prerequisites](docs/DOCKER.md#fresh-host-installation) and [Roformer setup](docs/DOCKER.md#enable-offline-instrumental-preparation).

Once running, scan the TV QR code or open the private invitation URL. Use **Session → Open Host Controls** to manage karaoke. The TV computer also has local controls at `http://127.0.0.1:8788/`.

## Develop locally

Install Rust through rustup using the pinned [toolchain](rust-toolchain.toml). Native playback also requires mpv. Start the server with a local MP4 library:

```sh
KARAOKE_LIBRARY_ROOT="/path/to/songs" cargo run --locked -p karaoke-server
```

The local guest page is at `http://127.0.0.1:8787/`. Open the local TV page to obtain the session invitation. The host and TV URLs are the same as in the Compose deployment.

Install the verification tools listed in [the CI workflow](.github/workflows/check.yml), plus Node.js, Python 3 and Docker Compose. The configuration tests use the Compose CLI without starting containers or requiring a GPU.

```sh
just check
```

See the [testing guide](docs/03-TESTING-AND-VERIFICATION.md) for the verification tiers and the [manual checks](docs/manual-checks.md) for real playback and phone tests.

## Project documentation

- [Current status and next steps](docs/STATUS.md)
- [Project brief](docs/00-PROJECT-BRIEF.md)
- [Architecture](docs/01-ARCHITECTURE.md)
- [Product specification](docs/SPEC.md)
- [Coding standards](docs/02-CODING-STANDARDS.md)
- [Development workflow](docs/04-WORKFLOW.md)
- [Dependencies](docs/DEPENDENCIES.md)

Licensed under the [MIT License](LICENSE).
