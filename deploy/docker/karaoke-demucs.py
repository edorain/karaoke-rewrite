#!/opt/karaoke-demucs/bin/python
"""Karaoke separator helper. Stdout carries FLAC data when invoked without arguments."""

import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
from decimal import Decimal

MODEL_FILE = "955717e8-8726e21a.th"
MODEL_SHA256 = "8726e21a993978c7ba086d3872e7608d7d5bfca646ca4aca459ffda844faa8b4"
SOURCE = "/proc/self/fd/0"
THREADS = 4
SAMPLE_RATE = 44100
WAV_LIMIT = 512 * 1024 * 1024


def extract(destination):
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
         "-c:a", "pcm_s16le", str(destination)],
        check=True,
    )


def select_device(torch):
    variant = os.environ.get("KARAOKE_DEMUCS_VARIANT")
    if variant == "cpu":
        return "cpu"
    if torch.cuda.is_available():
        return "cuda"
    if variant is not None:
        raise RuntimeError("CUDA is unavailable to the Demucs container")
    return "cpu"


def separate(model, source, destination, device):
    import soundfile
    import torch
    from demucs.apply import apply_model

    samples, _ = soundfile.read(source, dtype="float32", always_2d=True)
    mix = torch.from_numpy(samples.T)
    reference = mix.mean(0)
    center, scale = reference.mean(), reference.std()
    # Constant or silent input has no vocals to separate.
    if scale.isfinite() and scale > 1e-8:
        with torch.inference_mode():
            stems = apply_model(model, ((mix - center) / scale)[None], shifts=0, device=device)[0].cpu()
        vocals = model.sources.index("vocals")
        mix = sum(stem for index, stem in enumerate(stems) if index != vocals) * scale + center
    peak = mix.abs().max().clamp(min=1.0)
    soundfile.write(destination, (mix / peak).T.numpy(), SAMPLE_RATE, subtype="PCM_16")


def main():
    arguments = sys.argv[1:]
    if arguments not in ([], ["--check"]):
        raise ValueError("expected no arguments or --check")
    os.nice(10)
    os.environ["OMP_NUM_THREADS"] = str(THREADS)
    os.environ["OPENBLAS_NUM_THREADS"] = str(THREADS)
    # Bound local scratch files independently of the server's FLAC cache budget.
    _, hard_limit = resource.getrlimit(resource.RLIMIT_FSIZE)
    limit = WAV_LIMIT if hard_limit == resource.RLIM_INFINITY else min(WAV_LIMIT, hard_limit)
    resource.setrlimit(resource.RLIMIT_FSIZE, (limit, hard_limit))

    import soundfile
    import torch
    from demucs.states import load_model

    device = select_device(torch)
    torch.set_num_threads(THREADS)
    model_dir = Path(os.environ.get("KARAOKE_DEMUCS_MODEL_DIR", "/opt/karaoke-demucs/model"))
    with (model_dir / MODEL_FILE).open("rb") as checkpoint:
        if hashlib.file_digest(checkpoint, "sha256").hexdigest() != MODEL_SHA256:
            raise ValueError("HTDemucs checkpoint SHA-256 mismatch")
        checkpoint.seek(0)
        # This pinned checkpoint contains a serialized Demucs class.
        model = load_model(torch.load(checkpoint, map_location="cpu", weights_only=False)).eval()
    if arguments:
        if "WAV" not in soundfile.available_formats():
            raise ValueError("WAV support is unavailable")
        subprocess.run(["ffprobe", "-version"], check=True, stdout=subprocess.DEVNULL)
        return

    with tempfile.TemporaryDirectory(prefix="karaoke-demucs-") as directory:
        source = Path(directory) / "source.wav"
        accompaniment = Path(directory) / "accompaniment.wav"
        extract(source)
        separate(model, source, accompaniment, device)
        subprocess.run(
            ["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-i", str(accompaniment),
             "-map", "0:a:0", "-f", "flac", "pipe:1"],
            check=True,
        )


if __name__ == "__main__":
    main()
