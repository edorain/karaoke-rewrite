#!/usr/bin/env python3
"""Test the local Mel-Band Roformer helper and Compose preset without a GPU."""

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / "deploy/docker/karaoke-roformer.py"
sys.dont_write_bytecode = True


def load_helper():
    spec = importlib.util.spec_from_file_location("karaoke_roformer", HELPER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class RoformerConfiguration(unittest.TestCase):
    def test_preset_uses_local_read_only_models_and_distinct_cache(self):
        command = ["docker", "compose", "--env-file", "deploy/docker/example.env",
                   "-f", "compose.yaml", "-f", "compose.instrumentals.roformer.yaml",
                   "config", "--format", "json"]
        environment = dict(os.environ, KARAOKE_SEPARATOR_CACHE_DIR="/tmp/karaoke-cache",
                           KARAOKE_ROFORMER_MODEL_DIR="/tmp/karaoke-models")
        services = json.loads(subprocess.check_output(command, cwd=ROOT, env=environment))["services"]
        karaoke = services["karaoke"]
        self.assertEqual(karaoke["build"]["target"], "instrumentals-roformer")
        self.assertEqual(karaoke["environment"]["KARAOKE_SEPARATOR_BIN"], "/usr/local/bin/karaoke-roformer")
        self.assertEqual(karaoke["environment"]["KARAOKE_SEPARATOR_CACHE_KEY"],
                         "melband_becruily_a8da6632_as0491_cu126_o4_f24_v1")
        self.assertTrue(karaoke["gpus"])
        mount = next(v for v in karaoke["volumes"] if v["target"] == "/models")
        self.assertTrue(mount["read_only"])
        self.assertFalse(mount["bind"]["create_host_path"])
        for name in ("guest-socket", "guest-publish"):
            self.assertEqual(services[name]["image"], karaoke["image"])
            self.assertFalse(services[name].get("gpus"))
            self.assertFalse(any(v["target"] == "/models" for v in services[name]["volumes"]))

    def test_model_files_must_match_both_pinned_hashes(self):
        helper = load_helper()
        files = {"model.ckpt": b"model", "model.yaml": b"configuration"}
        hashes = {name: hashlib.sha256(data).hexdigest() for name, data in files.items()}
        with tempfile.TemporaryDirectory() as directory, patch.object(helper, "MODEL_FILES", hashes):
            base = Path(directory)
            source = base / "source"
            source.mkdir()
            for name, data in files.items():
                (source / name).write_bytes(data)
            staged = base / "staged"
            staged.mkdir()
            helper.stage_model_files(source, staged)
            for name, data in files.items():
                self.assertEqual((staged / name).read_bytes(), data)
            self.assertEqual(json.loads((staged / "download_checks.json").read_text())["roformer_download_list"], {})
            (source / "model.yaml").write_bytes(b"bad")
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                helper.stage_model_files(source, base / "unused")
            (source / "model.yaml").unlink()
            with self.assertRaises(FileNotFoundError):
                helper.stage_model_files(source, base / "unused")

    def test_cuda_is_required(self):
        helper = load_helper()
        with self.assertRaisesRegex(RuntimeError, "CUDA is unavailable"):
            helper.require_cuda(SimpleNamespace(cuda=SimpleNamespace(is_available=lambda: False)))
        helper.require_cuda(SimpleNamespace(cuda=SimpleNamespace(is_available=lambda: True)))


if __name__ == "__main__":
    unittest.main()
