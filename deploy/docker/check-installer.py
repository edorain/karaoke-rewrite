#!/usr/bin/env python3
"""Exercise the installer with real Compose parsing and simulated host services."""

import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
DOCKER = shutil.which("docker")

FAKE_COMMAND = r'''#!/usr/bin/env python3
import os, sys, json
from pathlib import Path
name = Path(sys.argv[0]).name
args = sys.argv[1:]
with open(os.environ['COMMAND_LOG'], 'a') as log:
    log.write(json.dumps([name, *args]) + '\n')
if name == 'docker':
    if 'config' in args and args[0] == 'compose':
        os.execv(os.environ['REAL_DOCKER'], [os.environ['REAL_DOCKER'], *args])
    if args[0] == 'compose' and args[-1] == 'version' and os.environ.get('MISSING_COMPOSE'):
        sys.exit(1)
    if args[0] == 'info':
        if os.environ.get('REQUIRE_SUDO') and not os.environ.get('VIA_SUDO'):
            sys.exit(1)
        print('[]')
    elif args[0] == 'context':
        print('unix:///var/run/docker.sock')
    elif args[0] == 'run':
        sys.exit(0 if os.environ.get('GPU') and not os.environ.get('GPU_CONTAINER_FAIL') else 1)
    elif args[0] == 'compose' and 'ps' in args:
        if os.environ.get('RUNNING'):
            print('karaoke')
    elif args[0] == 'compose' and 'build' in args and os.environ.get('FAIL_BUILD'):
        sys.exit(1)
    elif args[0] == 'compose' and 'pull' in args and os.environ.get('FAIL_PULL'):
        sys.exit(1)
    elif args[0] == 'compose' and 'run' in args and os.environ.get('FAIL_SEPARATOR'):
        sys.exit(1)
    elif args[0] == 'compose' and 'logs' in args:
        print('Guest join URL: test')
elif name == 'sudo':
    os.environ['VIA_SUDO'] = '1'
    os.execvp(args[0], args)
elif name == 'ip':
    if 'route' in args:
        print('default via 192.168.1.1 dev eth0')
    else:
        print('2: eth0    inet 192.168.1.20/24 scope global eth0')
        print('3: wlan0    inet 10.0.0.20/24 scope global wlan0')
elif name == 'nvidia-smi':
    sys.exit(0 if os.environ.get('GPU') else 1)
elif name == 'sha256sum':
    if not os.environ.get('VALID_MODELS'):
        sys.exit(1)
elif name == 'curl':
    if args[-1].startswith('https://'):
        if args[-1].startswith('https://huggingface.co/') and os.environ.get('FAIL_PRIMARY_DOWNLOAD'):
            sys.exit(1)
        Path(args[args.index('--output') + 1]).write_bytes(b'test download')
        sys.exit(0)
    if '/health' in args[-1] and ':8788' in args[-1] and '127.0.0.1' not in args[-1]:
        sys.exit(7)
    url = args[-1]
    print('204' if url.endswith('/health') else '401' if url.endswith('/library') else
          '404' if ':8787' in url and ('/tv' in url or '/debug' in url) else
          '308' if url.endswith('/admin-preview') else '200', end='')
'''


class Installer(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="karaoke-installer-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.project = self.root / "project"
        self.project.mkdir()
        for source in ROOT.glob("compose*.yaml"):
            shutil.copy(source, self.project)
        (self.project / "deploy/docker").mkdir(parents=True)
        shutil.copy(ROOT / "deploy/docker/check.sh", self.project / "deploy/docker")
        if (ROOT / "install.sh").exists():
            shutil.copy(ROOT / "install.sh", self.project)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        for name in ("docker", "sudo", "ip", "nvidia-smi", "sha256sum", "curl"):
            script = self.bin / name
            script.write_text(FAKE_COMMAND)
            script.chmod(0o755)
        self.home = self.root / "home"
        self.home.mkdir()
        self.runtime = self.root / "runtime"
        (self.runtime / "pulse").mkdir(parents=True)
        for path in (self.runtime / "wayland-1", self.runtime / "pulse/native"):
            server = socket.socket(socket.AF_UNIX)
            server.bind(str(path))
            self.addCleanup(server.close)
        self.log = self.root / "commands"
        self.env = {key: value for key, value in os.environ.items()
                    if not key.startswith(("KARAOKE_", "COMPOSE_", "DOCKER_"))}
        self.env.update(PATH=f"{self.bin}:{os.environ['PATH']}", HOME=str(self.home),
                        XDG_RUNTIME_DIR=str(self.runtime), WAYLAND_DISPLAY="wayland-1",
                        REAL_DOCKER=DOCKER, COMMAND_LOG=str(self.log))

    def run_installer(self, answers, *arguments, **environment):
        return subprocess.run(["bash", str(self.project / "install.sh"), *arguments], cwd=self.root,
                              env=dict(self.env, **environment), input=answers, text=True,
                              capture_output=True, timeout=15)

    def resolved(self):
        return json.loads(subprocess.check_output([DOCKER, "compose", "config", "--format", "json"],
                                                  cwd=self.project, env=self.env))["services"]

    def commands(self):
        return [json.loads(line) for line in self.log.read_text().splitlines()]

    def tag_release(self, version="v0.1.0"):
        for args in (("init", "-q"), ("-c", "user.name=Test", "-c", "user.email=test@example.com",
                                      "commit", "--allow-empty", "-qm", "Release"), ("tag", version),
                     ("checkout", "-q", "--detach", version)):
            subprocess.run(["git", *args], cwd=self.project, check=True, capture_output=True)

    def test_tagged_release_pulls_each_preset_without_building(self):
        for preset, variant in ((4, "basic"), (3, "demucs-cpu"), (2, "demucs-cuda"), (1, "roformer")):
            with self.subTest(preset=preset):
                if not (self.project / ".git").exists():
                    self.tag_release()
                (self.project / ".env").unlink(missing_ok=True)
                self.log.unlink(missing_ok=True)
                answers = f"\n\n\n{preset}\n" + ("\n\n\n" if preset == 1 else "") + ("\n" if preset != 4 else "") + "\n"
                result = self.run_installer(answers, GPU="yes", VALID_MODELS="yes")
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                image = f"ghcr.io/edorain/karaoke-rewrite:v0.1.0-{variant}"
                for service in self.resolved().values():
                    self.assertEqual(service["image"], image)
                    self.assertNotIn("build", service)
                    self.assertEqual(service["pull_policy"], "missing")
                commands = self.commands()
                self.assertIn(["docker", "compose", "pull", "--policy", "missing", "karaoke"], commands)
                self.assertFalse(any("build" in cmd for cmd in commands))

    def test_future_release_uses_karustoke_registry(self):
        self.tag_release("v0.1.1")
        result = self.run_installer("\n\n\n4\n\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for service in self.resolved().values():
            self.assertEqual(service["image"], "ghcr.io/edorain/karustoke:v0.1.1-basic")

    def test_failed_release_pull_can_retry_or_fall_back_to_local_build(self):
        self.tag_release()
        result = self.run_installer("\n\n\n4\n\n", FAIL_PULL="yes")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Image pull failed", result.stderr)
        self.assertFalse(any("up" in cmd for cmd in self.commands()))
        original = (self.project / ".env").read_bytes()
        result = self.run_installer("\n\n\n\n\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((self.project / ".env").read_bytes(), original)
        result = self.run_installer("\n\n\n\n\n", "--local-build")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:local")
        self.assertIn(["docker", "compose", "build", "karaoke"], self.commands())

    def test_branch_checkout_builds_even_when_head_has_a_release_tag(self):
        self.tag_release()
        subprocess.run(["git", "switch", "-c", "development"], cwd=self.project, check=True, capture_output=True)
        result = self.run_installer("\n\n\n4\n\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:local")

    def test_runtime_helpers_are_in_the_image_build_context(self):
        included = (ROOT / ".dockerignore").read_text().splitlines()
        for line in (ROOT / "Dockerfile").read_text().splitlines():
            if line.startswith("COPY ") and "deploy/docker/" in line:
                source = next(word for word in line.split() if word.startswith("deploy/docker/"))
                self.assertIn(f"!{source}", included)
                self.assertTrue((ROOT / source).is_file())

    def test_fresh_base_install_with_literal_path_and_second_interface(self):
        library = self.home / "songs $mix #1 'live' \"quoted\" \\"
        result = self.run_installer(f"{library}\n10.0.0.20\n\n\n\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        services = self.resolved()
        self.assertEqual(services["karaoke"]["image"], "karaoke:local")
        self.assertIsNone(services["karaoke"]["environment"].get("KARAOKE_MPV_SCREEN"))
        # Compose escapes dollar signs when rendering a reusable configuration.
        self.assertEqual(services["karaoke"]["volumes"][0]["source"].replace("$$", "$"), str(library))
        resolved_env = subprocess.check_output([DOCKER, "compose", "config", "--environment"],
                                              cwd=self.project, env=self.env, text=True)
        self.assertIn(f"KARAOKE_LIBRARY_ROOT={library}\n", resolved_env)
        self.assertEqual(services["guest-publish"]["ports"][0]["host_ip"], "10.0.0.20")
        self.assertTrue(library.is_dir())
        self.assertIn("Guest join URL", result.stdout)

    def test_repeat_preserves_existing_custom_config_and_avoids_restart(self):
        first = self.run_installer("\n\n\n\n\n")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        config = self.project / ".env"
        with config.open("a") as file:
            file.write("\n# custom port\nKARAOKE_HOST_PORT=8765\nCUSTOM_SETTING='keep me'\n")
        original = config.read_bytes()
        result = self.run_installer("\n\n\n\n\n", RUNNING="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original)
        self.assertIn("running", result.stdout.lower())
        self.assertEqual(sum('build' in cmd for cmd in self.commands()), 1)

    def test_repeat_keeps_saved_answers_without_asking(self):
        library = self.home / "songs"
        first = self.run_installer(f"{library}\n10.0.0.20\nHDMI-A-1\n3\n\n\n")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        config = self.project / ".env"
        original = config.read_bytes()
        # Only the start confirmation remains, so one answer is enough.
        result = self.run_installer("\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(config.read_bytes(), original)
        for prompt in ("Song directory [", "LAN address [", "TV output", "Vocal separation [",
                       "Instrumental cache directory ["):
            self.assertNotIn(prompt, result.stderr)
        self.assertIn(f"Keeping song directory: {library}", result.stdout)
        self.assertIn("Keeping LAN address: 10.0.0.20", result.stdout)
        self.assertIn("Keeping TV output: HDMI-A-1", result.stdout)
        self.assertIn("Keeping vocal separation: HTDemucs (CPU)", result.stdout)
        self.assertIn("Keeping instrumental cache directory:", result.stdout)
        self.assertIn("--reconfigure", result.stdout)
        self.assertIn(["docker", "compose", "up", "-d", "--no-build"], self.commands())

    def test_repeat_keeps_roformer_and_still_checks_gpu_and_models(self):
        models = self.home / "models"
        models.mkdir()
        for name in ("mel_band_roformer_instrumental_becruily.ckpt",
                     "config_mel_band_roformer_instrumental_becruily.yaml"):
            (models / name).write_text("test")
        first = self.run_installer(f"\n\n\n\n{models}\n\n\n", GPU="yes", VALID_MODELS="yes")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        self.log.unlink()
        result = self.run_installer("\n", GPU="yes", VALID_MODELS="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Roformer model directory [", result.stderr)
        self.assertIn("Keeping vocal separation: Mel-Band Roformer", result.stdout)
        self.assertIn(f"Keeping Roformer model directory: {models}", result.stdout)
        self.assertTrue(any(cmd[:2] == ["docker", "run"] for cmd in self.commands()))
        # A saved preset that no longer passes its checks is asked about again.
        result = self.run_installer("4\n\n", GPU="yes", GPU_CONTAINER_FAIL="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("CUDA container access failed", result.stderr)
        self.assertIn("Vocal separation [", result.stderr)
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:local")

    def test_repeat_keeps_automatic_tv_output(self):
        first = self.run_installer("\n\n\n\n\n")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        result = self.run_installer("\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("TV output", result.stderr)
        self.assertIn("Keeping TV output: automatic", result.stdout)
        self.assertIsNone(self.resolved()["karaoke"]["environment"].get("KARAOKE_MPV_SCREEN"))

    def test_repeat_asks_only_for_missing_or_unusable_settings(self):
        first = self.run_installer("\n\n\n3\n\n\n")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        config = self.project / ".env"
        cache = self.home / "other-cache"
        lines = [line for line in config.read_text().splitlines()
                 if not line.startswith(("KARAOKE_SEPARATOR_CACHE_DIR=", "KARAOKE_LAN_IP="))]
        config.write_text("\n".join(lines) + '\nKARAOKE_LAN_IP="172.16.0.9"\n')
        result = self.run_installer(f"10.0.0.20\n{cache}\n\n")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotIn("Song directory [", result.stderr)
        self.assertNotIn("Vocal separation [", result.stderr)
        self.assertIn("Saved LAN address 172.16.0.9 is not available", result.stdout)
        self.assertIn("LAN address [", result.stderr)
        self.assertIn("Instrumental cache directory [", result.stderr)
        services = self.resolved()
        self.assertEqual(services["guest-publish"]["ports"][0]["host_ip"], "10.0.0.20")
        self.assertIn(str(cache), [volume["source"] for volume in services["karaoke"]["volumes"]])

    def test_reconfigure_asks_every_question_again(self):
        first = self.run_installer("\n\n\n\n\n")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        library = self.home / "new-songs"
        result = self.run_installer(f"{library}\n10.0.0.20\n\n3\n\n\n", "--reconfigure", "--local-build")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for prompt in ("Song directory [", "LAN address [", "TV output", "Vocal separation [",
                       "Instrumental cache directory ["):
            self.assertIn(prompt, result.stderr)
        self.assertNotIn("Keeping", result.stdout)
        services = self.resolved()
        self.assertEqual(services["karaoke"]["image"], "karaoke:instrumentals")
        self.assertEqual(services["karaoke"]["volumes"][0]["source"], str(library))
        self.assertEqual(services["guest-publish"]["ports"][0]["host_ip"], "10.0.0.20")

    def test_unknown_or_repeated_flags_show_usage(self):
        for arguments in (("--reconfigure", "--reconfigure"), ("--quiet",)):
            with self.subTest(arguments=arguments):
                result = self.run_installer("", *arguments)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("Usage: ./install.sh [--local-build] [--reconfigure]", result.stderr)
                self.assertFalse((self.project / ".env").exists())

    def test_missing_desktop_socket_leaves_configuration_untouched(self):
        result = self.run_installer("", WAYLAND_DISPLAY="missing")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Wayland", result.stderr)
        self.assertFalse((self.project / ".env").exists())

    def test_failed_build_preserves_valid_config_for_retry(self):
        result = self.run_installer("\n\n\n\n\n", FAIL_BUILD="yes")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:local")
        self.assertFalse(any('up' in cmd for cmd in self.commands()))
        original = (self.project / ".env").read_bytes()
        retry = self.run_installer("\n\n\n\n\n")
        self.assertEqual(retry.returncode, 0, retry.stdout + retry.stderr)
        self.assertEqual((self.project / ".env").read_bytes(), original)

    def test_cpu_selection_and_sudo(self):
        result = self.run_installer("\n\n\n3\n\n\n", REQUIRE_SUDO="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        services = self.resolved()
        self.assertEqual(services["karaoke"]["image"], "karaoke:instrumentals")
        self.assertFalse(services["karaoke"].get("gpus"))
        self.assertTrue(any(cmd[0] == "sudo" for cmd in self.commands()))

    def test_roformer_default_with_valid_models(self):
        models = self.home / "models"
        models.mkdir()
        for name in ("mel_band_roformer_instrumental_becruily.ckpt",
                     "config_mel_band_roformer_instrumental_becruily.yaml"):
            (models / name).write_text("test")
        result = self.run_installer(f"\n\n\n\n{models}\n\n\n", GPU="yes", VALID_MODELS="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        services = self.resolved()
        self.assertEqual(services["karaoke"]["image"], "karaoke:instrumentals-roformer")
        self.assertTrue(services["karaoke"]["gpus"])
        self.assertIn("Roformer", result.stdout)
        self.assertTrue(any("/usr/local/bin/karaoke-roformer" in cmd for cmd in self.commands()))

    def test_download_missing_models_directly_from_publishers(self):
        result = self.run_installer("\n\n\n\n\n\n\n\n", GPU="yes", VALID_MODELS="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        models = self.home / ".local/share/karaoke/roformer-models"
        self.assertEqual(len(list(models.iterdir())), 2)
        self.assertTrue(any(cmd[-1].startswith("https://huggingface.co/") for cmd in self.commands()))
        self.assertTrue(any(cmd[-1].startswith("https://github.com/nomadkaraoke/") for cmd in self.commands()))

    def test_failed_gpu_probe_requires_another_selection(self):
        result = self.run_installer("\n\n\n\n4\n\n", GPU="yes", GPU_CONTAINER_FAIL="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("CUDA container access failed", result.stderr)
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:local")

    def test_failed_model_readiness_check_never_starts_stack(self):
        result = self.run_installer("\n\n\n3\n\n\n", FAIL_SEPARATOR="yes")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Instrumental readiness check failed", result.stderr)
        self.assertFalse(any('up' in cmd for cmd in self.commands()))
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:instrumentals")

    def test_missing_compose_stops_with_guidance(self):
        result = self.run_installer("n\n", MISSING_COMPOSE="yes")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Docker prerequisites", result.stderr)
        self.assertFalse((self.project / ".env").exists())

    def test_checksum_failure_leaves_no_partially_installed_model(self):
        result = self.run_installer("\n\n\n\n\n\n4\n\n", GPU="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("Model download failed", result.stderr)
        models = self.home / ".local/share/karaoke/roformer-models"
        self.assertEqual(list(models.iterdir()), [])
        self.assertEqual(self.resolved()["karaoke"]["image"], "karaoke:local")

    def test_checkpoint_mirror_used_if_primary_download_fails(self):
        result = self.run_installer("\n\n\n\n\n\n\n\n", GPU="yes", VALID_MODELS="yes",
                                    FAIL_PRIMARY_DOWNLOAD="yes")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(any(cmd[-1].startswith("https://github.com/nomadkaraoke/") and
                            cmd[-1].endswith(".ckpt") for cmd in self.commands()))

    def test_invalid_configuration_never_replaces_existing_file(self):
        first = self.run_installer("\n\n\n\n\n")
        self.assertEqual(first.returncode, 0, first.stdout + first.stderr)
        config = self.project / ".env"
        with config.open("a") as file:
            file.write("\nKARAOKE_GUEST_PORT=invalid\n")
        original = config.read_bytes()
        result = self.run_installer("\n\n\n\n\n")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Invalid Compose configuration", result.stderr)
        self.assertEqual(config.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
