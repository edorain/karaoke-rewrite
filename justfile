set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# Inner loop: fast feedback
check-fast:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo nextest run --workspace --all-features

# Definition of done
check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo nextest run --workspace --all-features
    cargo test --workspace --doc
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
    cargo deny check
    cargo machete
    node crates/karaoke-server/assets/session.test.mjs
    python3 -B deploy/docker/check-instrumentals.py
    python3 -B deploy/docker/check-roformer.py
    python3 -B deploy/docker/check-installer.py
    just check-browser
    @echo "CHECK PASSED"

# The phone pages in a real Chromium against the native server and headless mpv
check-browser:
    cargo build -p karaoke-server
    node crates/karaoke-server/tests/phone-preview.mjs "${CARGO_TARGET_DIR:-target}/debug/karaoke-server"

# Before closing a phase (slow)
check-slow: check
    cargo llvm-cov nextest -p karaoke-core --fail-under-lines 90
    cargo mutants -p karaoke-core
    @echo "Run fuzz smoke: cargo fuzz run <target> -- -max_total_time=60"

fmt:
    cargo fmt --all
