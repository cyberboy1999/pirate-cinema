"""Exercise the owned fixture protocol and outcome verification in disposable data."""
from contextlib import closing
import hashlib
import os
from pathlib import Path
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from urllib.request import urlopen

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "smoke_owned_fixture.py"
ENV = dict(os.environ, GITHUB_ACTIONS="true", RUNNER_ENVIRONMENT="github-hosted")


class OwnedFixtureTest(unittest.TestCase):
    def test_history_validator_requires_exact_fx_id_and_name(self):
        with tempfile.TemporaryDirectory() as root:
            profile = Path(root)
            digest = "a" * 40
            (profile / "owned-fixture.hash").write_text(digest)
            with closing(sqlite3.connect(profile / "history.sqlite")) as db, db:
                db.execute("CREATE TABLE media_file_history (torrent_hash TEXT, file_index INT, file_name TEXT, playback_timecode INT, playback_duration INT, launch_count INT)")
                # An incorrect legacy index or unrelated name must never pass the gate.
                db.executemany("INSERT INTO media_file_history VALUES (?,?,?,?,?,?)", [
                    (digest, 0, "owned-fixture.mp4", 5, 40, 1),
                    (digest, 1, "wrong.mp4", 5, 40, 1),
                    ("b" * 40, 1, "owned-fixture.mp4", 5, 40, 1),
                ])
            def verify(*mode):
                return subprocess.run([sys.executable, str(SCRIPT), "verify", str(profile), *mode],
                                      env=ENV, capture_output=True, text=True)
            self.assertNotEqual(verify().returncode, 0)
            with closing(sqlite3.connect(profile / "history.sqlite")) as db, db:
                db.execute("INSERT INTO media_file_history VALUES (?,?,?,?,?,?)",
                           (digest, 1, "owned-fixture.mp4", 5, 40, 1))
            self.assertEqual(verify().stdout.strip(), "5")
            self.assertNotEqual(verify("resume").returncode, 0)
            with closing(sqlite3.connect(profile / "history.sqlite")) as db, db:
                db.execute("UPDATE media_file_history SET launch_count=2, playback_timecode=7 WHERE torrent_hash=? AND file_index=1 AND file_name=?",
                           (digest, "owned-fixture.mp4"))
            self.assertEqual(verify("resume").stdout.strip(), "7")

    def test_seed_and_saved_position(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            profile = root / "profile"
            fixture = root / "owned-fixture.mp4"
            data = bytes(range(256)) * 256
            fixture.write_bytes(data)
            process = subprocess.Popen(
                [sys.executable, "-u", str(SCRIPT), "serve", str(fixture), str(profile)],
                env=ENV, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            )
            try:
                for _ in range(100):
                    if (profile / "owned-fixture.ready").exists():
                        break
                    if process.poll() is not None:
                        self.fail(process.stderr.read())
                    time.sleep(.05)
                self.assertTrue((profile / "owned-fixture.ready").exists())
                digest = (profile / "owned-fixture.hash").read_text()
                ready = process.stdout.readline().strip().split()
                self.assertEqual(ready[:2], ["READY", digest])
                with urlopen(f"http://127.0.0.1:{ready[2]}/announce", timeout=3) as response:
                    compact = response.read().split(b"5:peers36:", 1)[1]
                self.assertEqual(compact[:4], b"\x7f\x00\x00\x01")
                port = struct.unpack(">H", compact[4:6])[0]
                with socket.create_connection(("127.0.0.1", port), timeout=3) as peer, peer.makefile("rb") as stream:
                    peer.sendall(b"\x13BitTorrent protocol"+bytes(8)+bytes.fromhex(digest)+b"-PCTEST-000000000000")
                    handshake = stream.read(68)
                    self.assertEqual(handshake[28:48], bytes.fromhex(digest))
                    for expected in [5, 1]:
                        length = struct.unpack(">I", stream.read(4))[0]
                        self.assertEqual(stream.read(length)[0], expected)
                    request = bytes([6]) + struct.pack(">III", 0, 0, 16384)
                    peer.sendall(struct.pack(">I",len(request))+request)
                    length = struct.unpack(">I",stream.read(4))[0]
                    block = stream.read(length)
                    self.assertEqual(block[0], 7)
                    self.assertEqual(block[9:], data[:16384])
                with closing(sqlite3.connect(profile / "history.sqlite")) as db, db:
                    self.assertEqual(db.execute("SELECT title FROM engine_library").fetchone(), ("Owned fixture",))
                    payload = db.execute("SELECT bytes FROM fx_torrent_metadata").fetchone()[0]
                    self.assertIn(b"7:privatei1e", payload)
                    self.assertIn(hashlib.sha1(data).digest(), payload)
                    db.execute("CREATE TABLE media_file_history (torrent_hash TEXT, file_index INT, file_name TEXT, playback_timecode INT, playback_duration INT, launch_count INT)")
                    db.execute("INSERT INTO media_file_history VALUES (?,1,?,5,40,1)", (digest, "owned-fixture.mp4"))
                result = subprocess.run([sys.executable, str(SCRIPT), "verify", str(profile)], env=ENV, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout.strip(), "5")
                bad = subprocess.run([sys.executable, str(SCRIPT), "verify", str(profile), "resume"], env=ENV, capture_output=True, text=True)
                self.assertNotEqual(bad.returncode, 0)
                with closing(sqlite3.connect(profile / "history.sqlite")) as db, db:
                    db.execute("UPDATE media_file_history SET launch_count=2, playback_timecode=7")
                result = subprocess.run([sys.executable, str(SCRIPT), "verify", str(profile), "resume"], env=ENV, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout.strip(), "7")
            finally:
                process.terminate()
                process.communicate(timeout=10)


if __name__ == "__main__":
    unittest.main()

