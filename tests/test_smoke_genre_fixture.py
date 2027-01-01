import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import unittest
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from scripts.smoke_genre_fixture import CATALOGS, POPULAR, label_payload, payload, verify, verify_titles


class GenreFixtureTest(unittest.TestCase):
    def test_scoped_payload(self):
        for kind, genre, group in CATALOGS.values():
            rows = payload(kind, genre, group)["metas"]
            self.assertEqual(len(rows), len({row["id"] for row in rows}))
            self.assertTrue(all(row["type"] == kind and row["genres"] == [genre] and row["name"].startswith("QA ") for row in rows))

    def test_russian_labels_use_exact_ids_and_leave_missing_fallback(self):
        query = 'SELECT ?id ?label WHERE { VALUES ?id { "tt0100001" "tt0100020" } FILTER(LANG(?label)="ru") }'
        ids, data = label_payload(query)
        self.assertEqual(ids, ["tt0100001", "tt0100020"])
        self.assertEqual(data["results"]["bindings"][0]["label"]["value"], "Проверка Action 01")
        self.assertFalse(any(row["id"]["value"] == "tt0100020" for row in data["results"]["bindings"]))
        with self.assertRaises(ValueError):
            label_payload(query.replace("tt0100001", "tt999999"))
        with self.assertRaises(ValueError):
            label_payload(query.replace('"ru"', '"en"'))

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
                        for result in pool.map(get, CATALOGS | POPULAR):
                            self.assertIn(b'"metas"', result)
                    verify(profile)
                    # Query each real synthetic batch via HTTP, then ensure the
                    # title-cache contract admits only requested positive/negative IDs.
                    cache = {}
                    for values in CATALOGS.values():
                        if values[1] == "Comedy":
                            continue
                        rows = payload(*values)["metas"]
                        ids = " ".join('"' + row["id"] + '"' for row in rows)
                        query = f'SELECT ?id ?label WHERE {{ VALUES ?id {{ {ids} }} FILTER(LANG(?label)="ru") }}'
                        result = json.loads(get("/genre-russian-titles?" + urllib.parse.urlencode({"query": query})))
                        labels = {row["id"]["value"]: row["label"]["value"] for row in result["results"]["bindings"]}
                        cache.update({row["id"]: {"checked_at": 1, "title": labels.get(row["id"])} for row in rows})
                    (profile / "catalog-cache/genres/russian-titles-v1.json").write_text(json.dumps(cache))
                    verify_titles(profile)
                    with self.assertRaises(AssertionError):
                        get(next(iter(CATALOGS)))
                        verify(profile)
                finally:
                    process.terminate()
                    process.wait(timeout=5)


if __name__ == "__main__":
    unittest.main()
