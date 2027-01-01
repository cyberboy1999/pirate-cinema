"""Exercise the Linux package orchestration with fake app/window commands, not GUI evidence."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "smoke_linux_package.sh"
RUNTIME = "a" * 64
MOCK = r'''#!/usr/bin/env python3
import os
from pathlib import Path
import sqlite3
import sys
import time

cmd = Path(sys.argv[0]).name
args = sys.argv[1:]
if cmd == "ffmpeg":
    if "-y" in args:
        Path(args[-1]).write_bytes(b"synthetic command fixture" * 1024)
    sys.exit(0)
if cmd == "openbox":
    time.sleep(120)
    sys.exit(0)
if cmd == "wmctrl":
    if args == ["-m"]:
        sys.exit(0)
    trace = Path(os.environ["PIRATE_CINEMA_SMOKE_TRACE"])
    if args == ["-l"]:
        if "playback_paused" in trace.read_text():
            print("0x00000001  0 localhost Pirate Cinema 1.0.3")
        sys.exit(0)
    assert args == ["-ic", "0x00000001"], args
    trace.with_suffix(".close").touch()
    sys.exit(0)
if cmd == "flatpak":
    if args[:3] == ["--user", "info", "--show-commit"]:
        print("a" * 64)
        sys.exit(0)
    assert args[:2] == ["run", "--user"] and args[-1] == "io.github.cyberboy1999.PirateCinema", args
    assert all(arg.startswith("--env=") for arg in args[2:-1]), args
    forwarded = dict(arg[6:].split("=", 1) for arg in args[2:-1])
    assert forwarded["GITHUB_ACTIONS"] == "true"
    assert forwarded["RUNNER_ENVIRONMENT"] == "github-hosted"
    assert str(Path.home() / ".var/app/io.github.cyberboy1999.PirateCinema/data") in forwarded["PIRATE_CINEMA_DATA_DIR"]
    os.environ.update(forwarded)
    package = "flatpak"
else:
    assert cmd.endswith(".AppImage") and args == ["--appimage-extract-and-run"], args
    package = "appimage"
mode = os.environ["PIRATE_CINEMA_SMOKE_PLAYBACK"]
with Path(os.environ["MOCK_RECEIPT"]).open("a") as out:
    print(package, mode, file=out)
profile = Path(os.environ["PIRATE_CINEMA_DATA_DIR"])
trace = Path(os.environ["PIRATE_CINEMA_SMOKE_TRACE"])
close = trace.with_suffix(".close")
close.unlink(missing_ok=True)
if mode == "resume":
    assert os.environ["PIRATE_CINEMA_SMOKE_RESUME"] == "5"
with sqlite3.connect(profile / "history.sqlite") as db:
    owned = (profile / "owned-fixture.hash").read_text()
    if mode == "initial":
        db.execute("CREATE TABLE media_file_history (torrent_hash TEXT,file_index INT,file_name TEXT,playback_timecode INT,playback_duration INT,launch_count INT)")
        db.execute("INSERT INTO media_file_history VALUES (?,1,'owned-fixture.mp4',5,40,1)", (owned,))
    else:
        db.execute("UPDATE media_file_history SET playback_timecode=7,launch_count=2")
markers = ["ui_ready", "playback_paused"]
markers += ["playback_started", "backward_seeked", "playback_resumed"] if mode == "initial" else ["resume_verified"]
trace.write_text("\n".join(markers) + "\n")
for _ in range(200):
    if close.exists():
        break
    time.sleep(.05)
else:
    sys.exit(1)
with trace.open("a") as out:
    out.write("close_requested\nprogress_flushed\nshutdown_worker_finished\nclose_enqueued\n")
'''


@unittest.skipUnless(sys.platform.startswith("linux"), "Linux package orchestration requires native Linux")
class LinuxPackageSmokeTest(unittest.TestCase):
    def test_refuses_local_host_before_install_or_launch(self):
        env = dict(os.environ, GITHUB_ACTIONS="false", RUNNER_ENVIRONMENT="self-hosted")
        result = subprocess.run(["bash", str(SCRIPT)], env=env, capture_output=True, text=True, timeout=5)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("CI-only smoke test", result.stderr)

    def run_package(self, mode):
        with tempfile.TemporaryDirectory() as path:
            root = Path(path)
            bin_dir = root / "bin"
            bin_dir.mkdir()
            for command in ("flatpak", "openbox", "wmctrl", "ffmpeg"):
                binary = bin_dir / command
                binary.write_text(MOCK)
                binary.chmod(0o755)
            package = root / ("owned.AppImage" if mode == "appimage" else "owned.flatpak")
            package.write_text(MOCK if mode == "appimage" else "synthetic bundle")
            sha = hashlib.sha256(package.read_bytes()).hexdigest()
            (root / "provenance.json").write_text(json.dumps({"name": package.name, "sha256": sha, "source": "b" * 40, "runtime": RUNTIME}))
            receipt = root / "receipt"
            env = dict(os.environ, GITHUB_ACTIONS="true", RUNNER_ENVIRONMENT="github-hosted", GITHUB_SHA="b" * 40,
                       HOME=str(root), RUNNER_TEMP=str(root), PATH=str(bin_dir) + os.pathsep + os.environ["PATH"], MOCK_RECEIPT=str(receipt))
            result = subprocess.run(["bash", str(SCRIPT), mode, str(package)], env=env, capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(receipt.read_text().splitlines(), [f"{mode} initial", f"{mode} resume"])
            self.assertIn(f"PASS: accepted {mode} package", result.stdout)

    def test_exact_appimage_command(self):
        self.run_package("appimage")

    def test_installed_flatpak_command_and_sandbox_profile(self):
        self.run_package("flatpak")


if __name__ == "__main__":
    unittest.main()
