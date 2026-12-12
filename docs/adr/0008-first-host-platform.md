# D8 · First host platform

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Target x86-64 Linux first, with an Arch-based Wayland desktop as the reference environment.

## Alternatives and consequences

Windows, macOS and Raspberry Pi would need separate packaging, output routing and hardware verification. This choice uses the available development platform.

## Verification

UNVERIFIED acceptance check. Cold-start on the reference host and verify fullscreen output, sound and the join screen on a directly attached TV.
