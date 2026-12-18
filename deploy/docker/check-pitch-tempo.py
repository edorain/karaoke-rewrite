"""Measure independent pitch and tempo using the packaged mpv's PCM output."""

import array
import json
import math
from pathlib import Path
import socket
import subprocess
import tempfile
import wave


def measure(path):
    with wave.open(str(path), "rb") as audio:
        assert audio.getnchannels() == 1 and audio.getsampwidth() == 2
        rate = audio.getframerate()
        samples = array.array("h", audio.readframes(audio.getnframes()))
    duration = len(samples) / rate
    # Exclude filter startup and drain transients from the pitch measurement.
    middle = samples[2 * rate:4 * rate]
    crossings = sum(a <= 0 < b for a, b in zip(middle, middle[1:]))
    frequency = crossings * rate / (len(middle) - 1)
    return duration, frequency


def check_live_controls(source, pitch):
    connection, engine = socket.socketpair()
    with connection, engine:
        connection.settimeout(10)
        process = subprocess.Popen([
            "mpv", "--no-config", "--vo=null", "--ao=null", "--pause",
            "--no-terminal", "--input-ipc-client=fd://1", "--", str(source),
        ], stdout=engine, stdin=subprocess.DEVNULL)
        engine.close()
        try:
            with connection.makefile("rb") as messages:
                def receive():
                    line = messages.readline()
                    assert line, "mpv closed IPC unexpectedly"
                    return json.loads(line)

                request_id = 0

                def command(*args):
                    nonlocal request_id
                    request_id += 1
                    connection.sendall(json.dumps({
                        "command": args, "request_id": request_id,
                    }).encode() + b"\n")
                    while True:
                        response = receive()
                        if response.get("request_id") == request_id:
                            assert response["error"] == "success", response
                            return response.get("data")

                while receive().get("event") != "playback-restart":
                    pass
                assert command("get_property", "pause") is True
                command("af", "set", f"rubberband=pitch-scale={pitch}")
                command("set_property", "speed", 1.25)
                assert command("get_property", "speed") == 1.25
                assert command("get_property", "pause") is True
                command("observe_property", 1, "time-pos")
                command("set_property", "pause", False)
                while True:
                    event = receive()
                    if event.get("name") == "time-pos" and (event.get("data") or 0) >= 1:
                        break
                before = command("get_property", "time-pos")
                command("af", "set", "rubberband=pitch-scale=1")
                command("set_property", "speed", 1)
                after = command("get_property", "time-pos")
                assert abs(after - before) < 0.5, (before, after)
                assert command("get_property", "pause") is False
                assert command("get_property", "speed") == 1
                print("Live IPC: changes accepted while paused and playing")
        finally:
            process.terminate()
            process.wait(timeout=10)


def main():
    subprocess.run(["mpv", "--version"], check=True, timeout=10)
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "tone.mp4"
        subprocess.run([
            "ffmpeg", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", "color=c=black:s=160x90:r=25:d=8",
            "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=8",
            "-c:v", "libx264", "-c:a", "aac", "-shortest", str(source),
        ], check=True, timeout=30)
        pitch_up = math.pow(2, 3 / 12)
        cases = [
            ("baseline", 1, 1),
            ("pitch", pitch_up, 1),
            ("tempo", 1, 1.25),
            ("combined", pitch_up, 1.25),
        ]
        for name, pitch, speed in cases:
            output = Path(directory) / f"{name}.wav"
            subprocess.run([
                "mpv", "--no-config", "--no-video", "--ao=pcm",
                "--audio-format=s16", f"--ao-pcm-file={output}", "--untimed",
                "--no-terminal", "--no-input-terminal", "--audio-pitch-correction=yes",
                f"--af=rubberband=pitch-scale={pitch}", f"--speed={speed}",
                "--", str(source),
            ], check=True, timeout=30)
            duration, frequency = measure(output)
            print(f"{name}: {duration:.3f} s, {frequency:.1f} Hz")
            assert abs(duration - 8 / speed) < 0.25, (name, duration)
            assert abs(frequency - 440 * pitch) < 3, (name, frequency)
        check_live_controls(source, pitch_up)


if __name__ == "__main__":
    main()
