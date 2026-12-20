# Karaoke

A self-hosted karaoke system written in Rust. The host plays local songs on a connected TV, and guests use their phone browsers to browse the library, request songs and follow the shared queue.

Local MP4 playback works offline. YouTube search and downloads require internet access. Optional instrumental preparation runs locally using a CUDA or CPU backend.

## Run on a Linux host

The reference deployment uses Docker Compose, a Wayland desktop and PulseAudio-compatible audio. Follow the [Docker setup guide](docs/DOCKER.md) to configure the song directory, LAN address and desktop session, then build and start the service.

```sh
docker compose build karaoke
docker compose up --no-build
```

Open the complete private invitation URL printed at startup, or scan the QR code on the TV. After joining, open **Session → Open Host Controls** on any admitted device. A server restart requires a fresh invitation. On the TV computer, the local host controls remain at `http://127.0.0.1:8788/` and the browser TV display is at `http://127.0.0.1:8788/tv` by default.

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
