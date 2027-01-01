"""Real FFmpeg transport regression with synthetic video and owned HTTP only.

Compile a tiny driver importing the exact Rust input helper used by probe,
preflight and HLS encoding, so the tested args/env cannot drift from the app.
Run explicitly with rustc and ffmpeg on PATH (FFMPEG may select packaged binary).
"""
import http.server
import os
import pathlib
import re
import shutil
import socket
import subprocess
import tempfile
import threading
import time
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
FFMPEG = os.environ.get("FFMPEG", "ffmpeg")
RUSTC = os.environ.get("RUSTC", "rustc")


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        server = self.server
        server.requests.append((self.path, self.headers.get("Range")))
        first = len(server.requests) == 1
        mode = server.mode
        if mode in ("permanent503", "403", "404", "proxy") or (first and mode == "first503"):
            self.send_error({"403": 403, "404": 404, "proxy": 502}.get(mode, 503))
            return
        if first and mode == "disconnect":
            self.close_connection = True
            self.connection.shutdown(socket.SHUT_RDWR)
            self.connection.close()
            return
        video = server.video
        value = self.headers.get("Range")
        start, end = 0, len(video) - 1
        if value:
            match = re.fullmatch(r"bytes=(\d+)-(\d*)", value)
            if not match:
                self.send_error(416)
                return
            start = int(match[1])
            if match[2]:
                end = min(end, int(match[2]))
        if start > end:
            self.send_error(416)
            return
        self.send_response(206 if value else 200)
        self.send_header("Content-Type", "video/mp4")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - start + 1))
        if value:
            self.send_header("Content-Range", f"bytes {start}-{end}/{len(video)}")
        self.end_headers()
        data = video[start:end + 1]
        if first and mode == "truncated206":
            data = data[:512]
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            pass
        self.close_connection = True

    def log_message(self, *_):
        pass


class Fixture:
    def __init__(self, mode, video):
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.mode = mode
        self.server.video = video
        self.server.requests = []
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self.server

    def __exit__(self, *_):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()


@unittest.skipUnless(shutil.which(FFMPEG) and shutil.which(RUSTC), "requires real FFmpeg and Rust")
class LocalRecovery(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(cls.temp.cleanup)
        work = pathlib.Path(cls.temp.name)
        driver = work / "driver.rs"
        cls.driver = work / ("driver.exe" if os.name == "nt" else "driver")
        module = (ROOT / "desktop-rust/src/media_input.rs").as_posix()
        driver.write_text(f'#[path = "{module}"] mod media_input;\n' + r'''
use std::{process::{Command, exit}, env};
fn main() {
    let mut args = env::args().skip(1);
    let mut command = Command::new(args.next().unwrap());
    let fixed = args.next().unwrap() == "fixed";
    let operation = args.next().unwrap();
    let source = args.next().unwrap();
    command.args(["-hide_banner", "-nostdin", "-rw_timeout", "60000000"]);
    if operation == "seek" { command.args(["-ss", "3"]); }
    if fixed { media_input::append(&mut command, &source); }
    else { command.args(["-i", &source]); }
    if operation == "seek" {
        command.args(["-t", "3", "-map", "0:v:0", "-an", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-f", "mpegts", "pipe:1"]);
    }
    exit(command.status().unwrap().code().unwrap_or(1));
}
''', encoding="utf-8")
        subprocess.run([RUSTC, "--edition", "2021", str(driver), "-o", str(cls.driver)], check=True, timeout=30)
        media = work / "owned.mp4"
        subprocess.run([FFMPEG, "-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=160x90:rate=24", "-t", "9", "-c:v", "libx264", "-preset", "ultrafast", "-g", "48", "-pix_fmt", "yuv420p", "-y", str(media)], check=True, timeout=30)
        cls.video = media.read_bytes()
        cls.env = {k: v for k, v in os.environ.items() if k.lower() not in ("http_proxy", "https_proxy", "all_proxy", "no_proxy")}

    def run_media(self, source, op, fixed, env=None):
        return subprocess.run([str(self.driver), FFMPEG, "fixed" if fixed else "baseline", op, source], env=env or self.env, capture_output=True, timeout=10)

    @staticmethod
    def okay(result, op):
        if op == "probe":
            # ffmpeg -i intentionally exits nonzero without an output file.
            return b"Duration: 00:00:09.00" in result.stderr and b"Video:" in result.stderr
        return result.returncode == 0 and len(result.stdout) > 1000

    def exercise(self, mode, op, fixed, env=None):
        with Fixture(mode, self.video) as server:
            source = f"http://127.0.0.1:{server.server_port}/fx/{'a'*40}/stream/0"
            start = time.monotonic()
            result = self.run_media(source, op, fixed, env)
            return result, list(server.requests), time.monotonic() - start

    def test_transient_failures_recover_same_range_and_seek(self):
        for op in ("probe", "seek"):
            clean, clean_requests, _ = self.exercise("clean", op, False)
            self.assertTrue(self.okay(clean, op))
            fixed_clean, fixed_requests, _ = self.exercise("clean", op, True)
            self.assertTrue(self.okay(fixed_clean, op))
            self.assertEqual(clean_requests, fixed_requests)
            for mode in ("first503", "truncated206", "disconnect"):
                with self.subTest(op=op, mode=mode):
                    baseline, _, _ = self.exercise(mode, op, False)
                    if mode != "truncated206":
                        self.assertFalse(self.okay(baseline, op))
                    fixed, requests, _ = self.exercise(mode, op, True)
                    self.assertTrue(self.okay(fixed, op), fixed.stderr.decode(errors="replace"))
                    self.assertGreaterEqual(len(requests), 2)
                    if mode == "truncated206":
                        self.assertTrue(any(value == "bytes=512-" for _, value in requests))
                    if op == "seek":
                        self.assertEqual(clean.stdout, fixed.stdout)

    def test_retries_bounded_and_external_proxy_unchanged(self):
        for mode, expected in (("permanent503", 3), ("403", 1), ("404", 1)):
            with self.subTest(mode=mode):
                failed, requests, elapsed = self.exercise(mode, "probe", True)
                self.assertFalse(self.okay(failed, "probe"))
                self.assertEqual(len(requests), expected)
                self.assertLess(elapsed, 5)
        with Fixture("proxy", self.video) as trap:
            env = dict(self.env, http_proxy=f"http://127.0.0.1:{trap.server_port}", no_proxy="", NO_PROXY="")
            result, _, _ = self.exercise("clean", "probe", True, env)
            self.assertTrue(self.okay(result, "probe"))
            self.assertEqual(trap.requests, [])
            # Synthetic external hostname is resolved only by our owned proxy.
            result = self.run_media("http://qa.invalid/owned.mp4", "probe", True, env)
            self.assertFalse(self.okay(result, "probe"))
            self.assertEqual(len(trap.requests), 1)
            self.assertIn(trap.requests[0][0], ("http://qa.invalid/owned.mp4", "http://qa.invalid:80/owned.mp4"))


if __name__ == "__main__":
    unittest.main()
