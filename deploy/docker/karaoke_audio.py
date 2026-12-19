"""Decode the primary audio on the original video timeline for local separators."""

import json
import subprocess
from decimal import Decimal

SOURCE = "/proc/self/fd/0"
SAMPLE_RATE = 44100


def extract(destination, codec="pcm_s16le"):
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-protocol_whitelist", "file", "-f", "mov",
         "-select_streams", "v:0", "-show_entries", "stream=start_time", "-of", "json",
         SOURCE],
        check=True, stdout=subprocess.PIPE,
    )
    (video,) = json.loads(probe.stdout)["streams"]
    offset = format(-Decimal(video["start_time"]), "f")
    subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-copyts", "-itsoffset", offset,
         "-protocol_whitelist", "file", "-f", "mov", "-i", SOURCE, "-map", "0:a:0",
         "-ac", "2", "-af", f"aresample={SAMPLE_RATE}:async=1:first_pts=0",
         "-c:a", codec, str(destination)],
        check=True,
    )
