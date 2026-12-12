# Dependencies

One entry per external crate or tool. No dependency without an entry.

| Name | Version | Used in | Why | Alternatives considered | License | Maintenance check (date) |
|---|---|---|---|---|---|---|
| Rust toolchain | 1.100.1 | Development and CI | Compile edition 2024 and run pinned Cargo, Clippy, rustfmt and rustdoc | Floating stable can vary between runs | MIT OR Apache-2.0 (compiler and tools) | Stable point release checked 2026-12-12 |
| rustup | 1.29.3 locally | Development and CI | Install the compiler and components specified by the workspace | System compiler alone does not honor the workspace pin | MIT OR Apache-2.0 | Arch package checked 2026-12-12 |
| just | 1.59.0 | Development and CI | Run the same verification recipes locally and in CI | Shell scripts would duplicate the existing recipe entry points | CC0-1.0 | Release checked 2026-12-12 |
| cargo-nextest | 0.9.151 | Development and CI | Run workspace tests and report each case | Cargo's built-in test runner remains in use for doctests | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| cargo-deny | 0.22.2 | Development and CI | Check advisories, bans, licenses and sources | cargo-audit covers advisories only | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| cargo-machete | 0.10.1 | Development and CI | Detect unused manifest dependencies on stable Rust | cargo-udeps requires nightly | MIT | Release checked 2026-12-12 |
| cargo-llvm-cov | 0.9.4 | Development release check | Measure core line coverage with the pinned compiler and its LLVM tools | Invoking the LLVM tools directly requires bespoke reporting | MIT OR Apache-2.0 | Installed release checked 2026-12-12 |
| cargo-mutants | 27.1.0 | Development release check | Check whether tests detect incorrect core behavior | Hand-applied mutants do not enumerate the same changes reproducibly | MIT | Installed release checked 2026-12-12 |
| cargo-fuzz | 0.13.2 | Development release check | Run the protocol and filename fuzz targets | Randomized unit tests alone do not use coverage feedback | MIT OR Apache-2.0 | Installed release checked 2026-12-12 |
| libfuzzer-sys | 0.4.13 | Standalone development fuzz workspace | Provide the coverage-guided fuzz engine to the targets | A custom driver would duplicate the engine and its corpus handling | (MIT OR Apache-2.0) AND NCSA | Installed release checked 2026-12-12. The human approved a version-scoped NCSA exception for this package only. |
| actions/checkout | 7.0.0, pinned commit | CI | Check out the repository with read access before verification | Manual git clone and credential management | MIT | Release checked 2026-12-12 |
| thiserror | 2.0.18 | Core, protocol and server | Derive typed command rejections with actionable messages | Handwritten implementations of Display and Error | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| proptest | 1.11.0 | karaoke-core tests | Generate and shrink command sequences to exercise invariants | QuickCheck or hand-written generators | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| axum | 0.8.9 | karaoke-server | Serve HTTP routes and bounded WebSocket upgrades on Tokio | Direct hyper and tungstenite require manual routing and upgrade handling | MIT | Release checked 2026-12-12 |
| Tokio | 1.54.2 | Server and player | Run the single-writer actor, bounded channels and network listener, and supervise the mpv subprocess | Threads and synchronous channels require separate networking and shutdown coordination | MIT | Release checked 2026-12-12 |
| tokio-util | 0.7.20 | karaoke-server | Propagate cancellation to supervised tasks | Manual shutdown messages need ownership and broadcast coordination | MIT | Release checked 2026-12-12 |
| Serde | 1.0.228 | karaoke-protocol | Define strict versioned wire shapes | Handwritten JSON field validation | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| serde_json | 1.0.157 | Protocol and player | Parse WebSocket frames and mpv's IPC boundary | A handwritten JSON parser would duplicate format and Unicode handling | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| getrandom | 0.3.4 | karaoke-server | Obtain server-issued token entropy from the OS | A general-purpose RNG or platform-specific file reads | MIT OR Apache-2.0 | Cached release checked 2026-12-12 |
| qrcode | 0.14.1 | karaoke-server | Encode the configured guest URL as an offline SVG for the TV | The `qrencode` executable adds a host package and subprocess | MIT OR Apache-2.0 | Published release and optional SVG feature checked on docs.rs |
| tracing | 0.1.44 | karaoke-server | Record structured callback and command diagnostics | String logs lose typed correlation fields | MIT | Release checked 2026-12-12 |
| tracing-subscriber | 0.3.23 | karaoke-server | Install the structured event subscriber in the composition root | A custom event formatter | MIT | Release checked 2026-12-12 |
| Insta | 1.49.0 | karaoke-protocol tests | Review stable wire snapshots inline | Raw string comparisons lack snapshot update tooling | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| tokio-tungstenite | 0.29.0 | karaoke-server tests | Exercise upgrades and message flow with real WebSocket clients | A handcrafted WebSocket client would need HTTP and frame handling | MIT | Version aligned with axum, checked 2026-12-12 |
| futures-util | 0.3.33 | karaoke-server tests | Use the async Stream and Sink adapters in the test clients | Handwritten polling wrappers | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| camino | 1.2.6 | karaoke-library | Preserve and validate UTF-8 library paths | Repeated conversion from platform-specific Path values | MIT OR Apache-2.0 | Release checked 2026-12-12 |
| caseless | 0.2.2 | karaoke-library | Apply Unicode full case folding for search, including multi-character folds | Lowercasing alone misses equivalences such as ß and ss | MIT | Unicode-rs release checked 2026-12-12 |
| unicode-normalization | 0.1.26 | karaoke-library | Normalize search keys without changing titles or song IDs | A handwritten table would duplicate the Unicode algorithm | (MIT OR Apache-2.0) AND Unicode-3.0 | Release checked 2026-12-12 |
| rustix | 1.1.6 | karaoke-library | Use Linux `openat2` for descriptor-relative checks and secure opens without unsafe application code | Canonicalizing a path and reopening it leaves a race | MIT OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | Cached release checked 2026-12-12 |
| tempfile | 3.27.0 | Library and server tests | Exercise actual files and symlinks in isolated directories | Handwritten temporary paths require cleanup and uniqueness handling | MIT OR Apache-2.0 | Cached release checked 2026-12-12 |
| mpv | 0.42.0 verified installed | Linux player | Decode media and expose playback controls over private JSON IPC | VLC or GStreamer would require native bindings and different packaging | GPL-2.0-or-later AND LGPL-2.1-or-later (Arch package) | Installed build checked 2026-12-12 |
| FFmpeg | 9.1 verified installed | Host smoke test | Generate a short local H.264 MP4 fixture | A checked-in video would add a binary asset | GPL-3.0-only (Arch package) | Installed build checked 2026-12-12 |
| Docker Engine and Compose | Linux Engine with Compose, Compose CLI 5.8.1 checked locally | Optional Linux container deployment | Build the locked application and publish the guest port on the LAN | Host-only networking relies on the host's local firewall allowance | Apache-2.0 (Moby and Compose) | Official documentation and local Compose CLI checked 2026-12-12 |
| Rust and Debian official images | `rust:1.100.1-trixie`, `debian:trixie-slim` | Container build and runtime | Build with the pinned compiler and use a slim runtime with mpv and socat | Copying a native host binary across distributions can mismatch glibc | Component licenses in the official images | Docker Hub manifests checked 2026-12-12 |
| socat | Debian 13 package, 1.8.0.3 | Docker guest relay | Forward only guest traffic between Docker's bridge and the guest loopback listener through a private Unix socket | A Rust forwarding service would add implementation and maintenance to the server | GPL-2.0-only with OpenSSL exception | Debian package and packaged executable checked 2026-12-12 |
| curl | 8.23.0 locally | Docker deployment smoke check | Check the running guest and host HTTP routes | A separate client program would duplicate HTTP handling | curl license | Installed CLI checked 2026-12-12 |

The lockfile aligns the WebSocket and test dependencies on Rand 0.9, getrandom 0.3 and Syn 2. Proptest 1.11, Serde 1.0.228, thiserror 2.0.18, futures-util 0.3.33 and tokio-macros 2.7.1 keep that graph compatible with the workspace duplicate-version lint. Recheck the full gate when updating these versions.
