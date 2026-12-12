# Rust toolchain

## Decision

Pin stable Rust 1.100.1 for the edition 2024 workspace. Keep rustfmt and Clippy on the same release as the compiler. Retain the LLVM tools component for the coverage tier.

The exact pin keeps local development and CI on the same compiler release. Update the pin deliberately and run the full workspace gate when upgrading.

## Verification

- VERIFIED. The cached Arch Linux package reports rustc 1.100.1, Cargo 1.100.1, Clippy 0.1.100 and rustfmt 1.11.0.
- VERIFIED. Rustup reports Rust 1.100.1 with rustfmt, Clippy and LLVM tools installed in the development environment.
