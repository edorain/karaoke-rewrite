#!/usr/bin/env python3
"""Check the instrumental Compose presets and Demucs device selection."""

import json
import os
from pathlib import Path
import runpy
import subprocess
import socket
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]


def services(*overrides):
    command = ["docker", "compose", "--env-file", "deploy/docker/example.env"]
    for filename in ("compose.yaml", *overrides):
        command.extend(("-f", filename))
    command.extend(("config", "--format", "json"))
    environment = dict(os.environ, KARAOKE_SEPARATOR_CACHE_DIR="/tmp/karaoke-compose-test")
    return json.loads(subprocess.check_output(command, cwd=ROOT, env=environment))["services"]


class InstrumentalConfiguration(unittest.TestCase):
    def test_each_preset_builds_the_image_used_by_all_services(self):
        instrumental = "compose.instrumentals.yaml"
        presets = (
            ((), "karaoke:local", None),
            ((instrumental,), "karaoke:instrumentals", "instrumentals"),
            ((instrumental, "compose.instrumentals.cpu.yaml"), "karaoke:instrumentals", "instrumentals"),
        )
        for overrides, image, target in presets:
            with self.subTest(overrides=overrides):
                configured = services(*overrides)
                self.assertEqual(configured["karaoke"]["build"].get("target"), target)
                for name in ("karaoke", "guest-socket", "guest-publish"):
                    self.assertEqual(configured[name]["image"], image, name)
                    self.assertEqual(configured[name]["pull_policy"], "never", name)
                    self.assertEqual("build" in configured[name], name == "karaoke", name)

    def test_default_instrumental_service_requests_cuda(self):
        configured = services("compose.instrumentals.yaml")
        karaoke = configured["karaoke"]
        self.assertEqual(karaoke["build"]["args"]["KARAOKE_TORCH_VARIANT"], "cu126")
        self.assertIn("_cu126_", karaoke["environment"]["KARAOKE_SEPARATOR_CACHE_KEY"])
        self.assertTrue(karaoke["gpus"])
        for name in ("guest-socket", "guest-publish"):
            self.assertFalse(configured[name].get("gpus"))

    def test_explicit_cpu_service_drops_the_gpu_request(self):
        karaoke = services("compose.instrumentals.yaml", "compose.instrumentals.cpu.yaml")["karaoke"]
        self.assertEqual(karaoke["build"]["args"]["KARAOKE_TORCH_VARIANT"], "cpu")
        self.assertIn("_cpu_", karaoke["environment"]["KARAOKE_SEPARATOR_CACHE_KEY"])
        self.assertFalse(karaoke.get("gpus"))

    def test_demucs_respects_the_image_backend(self):
        device = runpy.run_path(str(ROOT / "deploy/docker/karaoke-demucs.py"))["select_device"]
        visible_gpu = SimpleNamespace(cuda=SimpleNamespace(is_available=lambda: True))
        no_gpu = SimpleNamespace(cuda=SimpleNamespace(is_available=lambda: False))
        with patch.dict(os.environ, KARAOKE_DEMUCS_VARIANT="cu126"):
            self.assertEqual(device(visible_gpu), "cuda")
            with self.assertRaisesRegex(RuntimeError, "CUDA is unavailable"):
                device(no_gpu)
        with patch.dict(os.environ, KARAOKE_DEMUCS_VARIANT="cpu"):
            self.assertEqual(device(visible_gpu), "cpu")


class RelayLifetime(unittest.TestCase):
    def test_relays_depend_on_healthy_upstreams(self):
        configured = services()
        self.assertEqual(configured["guest-socket"]["depends_on"]["karaoke"]["condition"], "service_healthy")
        self.assertEqual(configured["guest-publish"]["depends_on"]["guest-socket"]["condition"], "service_healthy")
        for name in ("guest-socket", "guest-publish"):
            self.assertEqual(configured[name]["entrypoint"], ["/usr/local/bin/karaoke-relay"])

    def test_relay_stops_when_upstream_closes(self):
        with socket.socket() as upstream:
            upstream.bind(("127.0.0.1", 0))
            upstream.listen()
            upstream.settimeout(5)
            port = upstream.getsockname()[1]
            command = [
                sys.executable, str(ROOT / "deploy/docker/karaoke-relay.py"),
                f"127.0.0.1:{port}", sys.executable, "-c", "import threading; threading.Event().wait()",
            ]
            with subprocess.Popen(command) as relay:
                try:
                    connection, _ = upstream.accept()
                    connection.close()
                    self.assertIsNone(relay.poll())
                    upstream.close()
                    self.assertEqual(relay.wait(timeout=8), 0)
                finally:
                    if relay.poll() is None:
                        relay.kill()


if __name__ == "__main__":
    unittest.main()
