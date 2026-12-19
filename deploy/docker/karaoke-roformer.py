#!/opt/karaoke-roformer/bin/python
"""CUDA-only, offline instrumental separator with a locally supplied checkpoint."""

from contextlib import redirect_stdout
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import tempfile

MODEL_FILE = "mel_band_roformer_instrumental_becruily.ckpt"
MODEL_FILES = {
    MODEL_FILE: "a8da6632a1c25efb1c9be783ce9ea367d226d4b918cd6c3717c8b1d7a396041d",
    "config_mel_band_roformer_instrumental_becruily.yaml":
        "a222235643d329817a1123d82d8eb38392d919e90ed597e053de49c092d3b442",
}
THREADS = 4
WAV_LIMIT = 512 * 1024 * 1024


def stage_model_files(source, staged):
    for name, expected in MODEL_FILES.items():
        path = (source / name).resolve(strict=True)
        with path.open("rb") as asset:
            if hashlib.file_digest(asset, "sha256").hexdigest() != expected:
                raise ValueError(f"Roformer asset SHA-256 mismatch: {name}")
    for name in MODEL_FILES:
        (staged / name).symlink_to((source / name).resolve(strict=True))
    # Audio Separator already lists this model in its packaged registry. Supply
    # empty external registries so it never needs the upstream download list.
    keys = ("demucs_download_list", "vr_download_list", "mdx_download_list",
            "mdx_download_vip_list", "mdx23c_download_list", "mdx23c_download_vip_list",
            "roformer_download_list")
    (staged / "download_checks.json").write_text(json.dumps(dict.fromkeys(keys, {})))


def require_cuda(torch):
    if not torch.cuda.is_available():
        raise RuntimeError("CUDA is unavailable to the Roformer helper")


def load_separator(directory):
    from audio_separator.separator import Separator

    class OfflineSeparator(Separator):
        def download_file_if_not_exists(self, url, output_path, verify_checksum=False):
            # A missing or invalid asset must disable preparation, never fetch
            # a replacement from the network during a karaoke session.
            if not Path(output_path).is_file():
                raise RuntimeError(f"Missing local model asset: {Path(output_path).name}")
            if verify_checksum and not self.verify_model_file_checksum(output_path):
                raise RuntimeError(f"Invalid local model asset: {Path(output_path).name}")

    separator = OfflineSeparator(
        model_file_dir=str(directory), output_single_stem="Instrumental",
        normalization_threshold=1.0, use_autocast=True,
        mdxc_params={"segment_size": 256, "override_model_segment_size": False,
                     "batch_size": 1, "overlap": 4, "pitch_shift": 0},
    )
    separator.load_model(MODEL_FILE)
    return separator


def separate(separator, source, destination):
    import numpy as np
    import soundfile
    from karaoke_audio import SAMPLE_RATE

    samples, rate = soundfile.read(source, dtype="float32", always_2d=True)
    if rate != SAMPLE_RATE or samples.shape[1] != 2 or not np.isfinite(samples).all():
        raise ValueError("invalid separator input")
    instrumental = separator.separate_numpy(samples, rate)["Instrumental"]
    if instrumental.shape != samples.shape or not np.isfinite(instrumental).all():
        raise ValueError("invalid instrumental output")
    peak = max(1.0, float(np.abs(instrumental).max()))
    soundfile.write(destination, instrumental / peak, rate, subtype="PCM_24")


def main():
    arguments = sys.argv[1:]
    if arguments not in ([], ["--check"]):
        raise ValueError("expected no arguments or --check")
    os.nice(10)
    os.environ["OMP_NUM_THREADS"] = str(THREADS)
    os.environ["OPENBLAS_NUM_THREADS"] = str(THREADS)
    os.environ.pop("AUDIO_SEPARATOR_MODEL_DIR", None)
    _, hard_limit = resource.getrlimit(resource.RLIMIT_FSIZE)
    limit = WAV_LIMIT if hard_limit == resource.RLIM_INFINITY else min(WAV_LIMIT, hard_limit)
    resource.setrlimit(resource.RLIMIT_FSIZE, (limit, hard_limit))

    import torch
    from karaoke_audio import extract

    require_cuda(torch)
    torch.set_num_threads(THREADS)
    model_dir = Path(os.environ.get("KARAOKE_ROFORMER_MODEL_DIR", "/models"))
    with tempfile.TemporaryDirectory(prefix="karaoke-roformer-") as directory:
        scratch = Path(directory)
        # The image root is read-only. Keep any compiled numeric caches within
        # the same recoverable scratch directory as the extracted PCM.
        os.environ["NUMBA_CACHE_DIR"] = str(scratch / "numba")
        staged = scratch / "models"
        staged.mkdir()
        stage_model_files(model_dir, staged)
        # Reserve stdout exclusively for the helper's FLAC payload.
        with redirect_stdout(sys.stderr):
            separator = load_separator(staged)
            if arguments:
                subprocess.run(["ffprobe", "-version"], check=True, stdout=subprocess.DEVNULL)
                return
            source = scratch / "source.wav"
            output = scratch / "instrumental.flac"
            extract(source, codec="pcm_f32le")
            separate(separator, source, output)
        with output.open("rb") as audio:
            shutil.copyfileobj(audio, sys.stdout.buffer)


if __name__ == "__main__":
    main()
