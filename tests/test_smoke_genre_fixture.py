import os
import pathlib
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from scripts.smoke_genre_fixture import CATALOGS, payload, verify


class GenreFixtureTest(unittest.TestCase):
    def test_scoped_payload(self):
        for kind, genre, group in CATALOGS.values():
            rows = payload(kind, genre, group)["metas"]
            self.assertEqual(len(rows), len({row["id"] for row in rows}))
            self.assertTrue(all(row["type"] == kind and row["genres"] == [genre] and row["name"].startswith("QA ") for row in rows))

    def test_real_loopback_and_request_counts(self):
        with tempfile.TemporaryDirectory() as root:
            profile = pathlib.Path(root)
            env = dict(os.environ, GITHUB_ACTIONS="true", RUNNER_ENVIRONMENT="github-hosted")
            with subprocess.Popen([sys.executable, "-B", "scripts/smoke_genre_fixture.py", "serve", root], env=env) as process:
                try:
                    deadline = time.monotonic() + 5
                    port = profile / "genre-fixture.port"
                    while not port.exists() and time.monotonic() < deadline:
                        time.sleep(.05)
                    self.assertTrue(port.exists())
                    base = f"http://127.0.0.1:{port.read_text()}"
                    fixture_cache = profile / "catalog-cache/genres/movie-Action.json"
                    self.assertIn("QA stale Action", fixture_cache.read_text())
                    def get(route):
                        with urllib.request.urlopen(base + route, timeout=5) as response:
                            return response.read()
                    with ThreadPoolExecutor(max_workers=5) as pool:
                        for result in pool.map(get, CATALOGS):
                            self.assertIn(b'"metas"', result)
                    verify(profile)
                    with self.assertRaises(AssertionError):
                        get(next(iter(CATALOGS)))
                        verify(profile)
                finally:
                    process.terminate()
                    process.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
