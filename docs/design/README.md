# Layered mobile UI design

[Open the reviewed v2 mockup](mobile-night-layered-mockup.html) in a browser. It is a standalone prototype with simulated session data and playback.

## Design decisions

- The Songs/Queue card is layered over a Now Playing surface. Dragging the card or grip, tapping the grip, or tapping the mini player reveals the controls.
- The rounded top corners of the card are the intended visual affordance.
- Pause and Skip remain in the top bar. Any guest can skip a long outro, and the top placement guards against accidental taps. Skip used to ask “Skip for everyone” first; on 2026-12-25 the human chose to drop that confirmation, so Skip acts on the first press.
- The control pages are Playback, Sound and Lyrics. Video timing sits in a collapsed Advanced section within Lyrics.
- In landscape, navigation becomes a right-hand rail and the control pages use two columns.

## Implementation tracking

Implemented on the `guest-layered-ui` branch under [D22](../adr/0016-guest-host-parity.md) and the [layered phone interface rules](../SPEC.md#layered-phone-interface). Since [D24](../06-DECISIONS-FOR-THE-HUMAN.md) the seek track draws the playing audio's real loudness outline as centred bars ([seek track waveform](../SPEC.md#phase-3-seek-track-waveform)), with the plain progress bar until the outline is measured. D22 records the human's decision on shared seek, practice loops and lyric timing, which [the UI revamp tracking issue](https://github.com/edorain/karustoke/issues/2) and [the Now Playing controls issue](https://github.com/edorain/karustoke/issues/6) tracked.
