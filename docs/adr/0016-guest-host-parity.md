# 0016: Guest and host parity in the layered phone interface

Status: Accepted (scope of the remaining host-only rows awaits review)
Date: 2026-12-24

## Context

The human approved the [layered mobile UI design](../design/README.md) as the new phone interface on 2026-12-24 and asked for it to be built as drawn. The mockup gives every participant drag-to-seek, five-second jumps, a practice loop and lyric timing up to ±15 seconds with one-second steps. Under [D3](0003-guest-playback-controls.md) and [SEEK02](../SPEC.md#phase-3-shared-seek-and-practice-loop) seek is host-only, and [SUB05](../SPEC.md#phase-3-shared-subtitle-selection) bounds lyric timing at ±2000 ms.

The human's direction, in their words: "Guest should have those controls as well. Note that, we should revise the spec what's the difference between host and guests. Should be very minimal like host has those granular control of volume normalization. At the same time, aim to resuse the UI, so it's like host mode is just un-hide some components in guest view."

## Options

1. Keep seek host-only and omit the new controls. Smallest change, but does not match the approved design.
2. Give both roles every playback control in the mockup, keep host-only administration, and serve one interface whose Host mode only reveals extra components. Matches the direction above.

## Decision

Option 2.

- Both roles may seek, jump five seconds back or forward, start, adjust and end a practice loop, and adjust lyric timing from −15000 to +15000 ms in 50 ms increments. These are shared playback settings, validated on the server with the existing current-load token rules.
- Both roles may reorder pending entries, remove any pending entry and clear the pending queue. Approved 2026-12-24.
- Host keeps the granular controls: loudness normalization bypass and parameters (D15), and the library and download administration (rescan, library rename and delete, download cancellation).
- The guest page and the LAN Host page are the same document. Host mode reveals the host components and changes nothing else in the layout.

## Consequences

- SEEK02 no longer requires Host. The seek range is published to every connection.
- Q02 reorder, remove-any and Q03 clear no longer require Host. The D4 confirmation before a clear still applies to every role.
- A practice loop is new shared playback state. It ends on skip, restart, a new load, an explicit end, or a seek outside the loop.
- Existing tests that assert host-only seek change in a reviewed `test-change:` commit.
- The Chromium regressions that measure the previous guest layout must be rewritten for the layered interface.

## Verification

UNVERIFIED until the tests in the implementing commits pass. Physical phones remain UNVERIFIED.
