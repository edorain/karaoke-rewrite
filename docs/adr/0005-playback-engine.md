# D5 · Playback engine

Status: Accepted · 2026-12-12 · Delegated design decision

## Decision

Use mpv as a supervised subprocess with private JSON IPC on Linux. Correlate engine load identifiers with PlayToken before handing observations to the actor.

Use one process and an inherited Unix socket pair per load generation. Pass the media descriptor checked by the library as stdin and open it inside mpv as `fd://0`. This keeps the engine within the verified source even if its path changes after opening. Playback starts paused. The actor authorizes playback after the adapter matches the load to the process's playlist entry ID. Closing IPC asks mpv to exit before bounded forced termination and reaping if needed.

## Alternatives and consequences

GStreamer playbin offers a message bus and selectable sinks but requires a suitable plugin set. VLC via libVLC would introduce a native binding and a packaging boundary. A separate mpv process gives the adapter a restart boundary.

## Verification

VERIFIED in automated IPC parser, worker and actor tests. The adapter binds load observations to the expected playlist entry ID. The worker reports missing media and failed process startup with the affected token. The actor schedules the next generation and ignores an old end event.

UNVERIFIED on the host TV. Repeat the [manual checks](../manual-checks.md) before release. Reopen if fullscreen placement, independent pitch and tempo, or bounded recovery fails.

### Local spike

VERIFIED on x86-64 Linux. Generated a one-second H.264/AAC MP4 with FFmpeg. mpv 0.42.0 decoded both streams using null outputs and reached end of file with speed 1.1, audio delay 0.1 seconds and a Rubber Band pitch factor of 1.05946. The process hung during teardown after a PulseAudio permission error and had to be killed. The installed option list includes fullscreen output selection by name and subtitle delay. GStreamer playbin with fake sinks failed on the same file because its QuickTime/ISO plugin was missing. No VLC executable was found on PATH.

UNVERIFIED. A JSON IPC probe was blocked by a socket permission error. On the target host, test request/reply correlation, replace a playing file, kill the engine mid-load, and verify bounded shutdown and exactly one advance. Test fullscreen on the second display, audible pitch independently of tempo, audio delay, subtitle selection and offset, and a clean offline installation. Headless decoding cannot establish perceptual quality or display routing.

### Packaged pitch and tempo probe

VERIFIED on 2026-12-18. Run `python3 deploy/docker/check-pitch-tempo.py` with mpv and FFmpeg installed, or run it inside the instrumental image with the probe mounted read-only:

```sh
docker run --rm --network=none \
  --volume "$PWD/deploy/docker/check-pitch-tempo.py:/probe.py:ro" \
  --entrypoint python3 karaoke:instrumentals /probe.py
```

The locally built instrumental image contains mpv 0.40.0. In an offline Podman run, its Rubber Band pitch scale and pitch-corrected playback speed independently changed the frequency and duration of a generated 440 Hz tone. The four cases measured baseline, three semitones up, 125% tempo, and both changes together. The probe asserts each expected frequency and duration. The same probe exercised live filter and speed changes over the inherited IPC socket with headless video and audio outputs. mpv accepted changes in both paused and playing states, maintained the phase and kept the reported position within 500 ms across the playing change. Actual deployed Docker, video and subtitle continuity, instrumental audio switching and audible quality remain UNVERIFIED.

[mpv manual](https://mpv.io/manual/stable/) · [GStreamer playbin](https://gstreamer.freedesktop.org/documentation/playback/playbin.html)
