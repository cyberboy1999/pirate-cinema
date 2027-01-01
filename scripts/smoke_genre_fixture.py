"""Loopback-only owned synthetic metadata for the exact installed GUI check."""
import json
import os
import pathlib
import re
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

CATALOGS = {
    "/catalog/movie/top/genre=Action.json": ("movie", "Action", 1),
    "/catalog/series/top/genre=Drama.json": ("series", "Drama", 2),
    "/catalog/movie/top/genre=Sci-Fi.json": ("movie", "Sci-Fi", 3),
    "/catalog/series/top/genre=Reality-TV.json": ("series", "Reality-TV", 4),
    "/catalog/movie/top/genre=Comedy.json": ("movie", "Comedy", 5),
}
# Same IMDb identities deliberately overlap the default genres. The two
# Popular shelves display 18 of 20 entries and must reuse shared labels.
POPULAR = {
    "/catalog/movie/top.json": CATALOGS["/catalog/movie/top/genre=Action.json"],
    "/catalog/series/top.json": CATALOGS["/catalog/series/top/genre=Drama.json"],
}


def payload(kind, genre, group):
    return {"metas": [{
        "id": f"tt{group:02d}{index:05d}", "type": kind, "name": f"QA {genre} {index:02d}",
        "genres": [genre], "releaseInfo": "2025"
    } for index in range(1, 21)]}


def label_payload(query):
    match = re.search(r'VALUES \?id \{([^}]+)\}', query)
    if not match or 'FILTER(LANG(?label)="ru")' not in query:
        raise ValueError("invalid Russian label lookup")
    ids = re.findall(r'"(tt\d+)"', match.group(1))
    allowed = {row["id"]: row for values in CATALOGS.values() for row in payload(*values)["metas"]}
    if not ids or len(ids) > 50 or len(set(ids)) != len(ids) or any(id not in allowed for id in ids):
        raise ValueError("unexpected title IDs")
    # Keep one deliberately unlocalized card per shelf and inject an unused
    # ID: the application must keep its original fallback and reject strangers.
    rows = [{"id": {"value": id}, "label": {"value": "Проверка " + allowed[id]["name"][3:]}}
            for id in ids if not id.endswith("00020")]
    rows.append({"id": {"value": "tt999998"}, "label": {"value": "Чужая карточка"}})
    return ids, {"results": {"bindings": rows}}


def serve(profile):
    profile = pathlib.Path(profile)
    # A deliberately expired owned movie cache must appear before the
    # delayed background refresh. The other default starts entirely empty.
    cache = profile / "catalog-cache" / "genres"
    cache.mkdir(parents=True, exist_ok=False)
    (cache / "movie-Action.json").write_text(json.dumps({
        "fetched_at": 1, "items": [{
            "id": "tt999999", "title": "QA stale Action", "original_title": "QA stale Action",
            "year": 2025, "rating": None, "poster_url": None, "overview": None, "genres": ["Action"]
        }]
    }), encoding="utf-8")
    log = profile / "genre-requests.log"
    with log.open("x", encoding="ascii"):
        pass
    title_log = profile / "genre-title-requests.log"
    with title_log.open("x", encoding="ascii"):
        pass

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path in CATALOGS or self.path in POPULAR:
                with log.open("a", encoding="ascii") as out:
                    out.write(self.path + "\n")
                kind, genre, group = (CATALOGS | POPULAR)[self.path]
                if self.path in CATALOGS and genre == "Action":
                    time.sleep(2.5)
                if genre == "Comedy":
                    time.sleep(1.5)
                body = payload(kind, genre, group)
            elif urlparse(self.path).path == "/genre-russian-titles":
                try:
                    query = parse_qs(urlparse(self.path).query)["query"][0]
                    ids, body = label_payload(query)
                except (KeyError, ValueError):
                    self.send_error(400)
                    return
                with title_log.open("a", encoding="ascii") as out:
                    out.write(",".join(ids) + "\n")
                time.sleep(0.3)
            else:
                self.send_error(404)
                return
            data = json.dumps(body).encode("ascii")
            try:
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            except (BrokenPipeError, ConnectionResetError):
                pass
        def log_message(self, *_):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        (profile / "genre-fixture.port").write_text(str(server.server_port), encoding="ascii")
        server.serve_forever()


def verify(profile):
    paths = (pathlib.Path(profile) / "genre-requests.log").read_text(encoding="ascii").splitlines()
    # Both defaults are requested once; selected kind/genre pairs are distinct.
    # Returning Home and switching back to a fresh cache may not refetch them.
    assert sorted(paths) == sorted(CATALOGS | POPULAR), f"Unexpected owned Home request counts: {paths}"
    print("PASS: exactly five genre and two Popular metadata HTTP requests; no repeat on Home/cache")


def verify_titles(profile):
    profile = pathlib.Path(profile)
    batches = (profile / "genre-title-requests.log").read_text(encoding="ascii").splitlines()
    expected = [set(row["id"] for row in payload(*values)["metas"])
                for values in CATALOGS.values() if values[1] != "Comedy"]
    actual = [batch.split(",") for batch in batches]
    all_ids = [id for batch in actual for id in batch]
    # The Popular and default genre shelves have overlapping identities.
    # Either may finish first; only missing visible IDs may be queried.
    assert 4 <= len(actual) <= 6 and all(0 < len(batch) <= 50 for batch in actual), f"Unexpected localization batches: {batches}"
    assert len(all_ids) == len(set(all_ids)) == 80 and set(all_ids) == set().union(*expected), f"Repeated/missing localization IDs: {batches}"
    cache = json.loads((profile / "catalog-cache/genres/russian-titles-v1.json").read_text(encoding="utf-8"))
    assert "tt999998" not in cache
    assert len(cache) == 80 and cache["tt0100001"]["title"] == "Проверка Action 01"
    assert cache["tt0100020"]["title"] is None
    print("PASS: shared batched Russian labels, exactly 80 unique IDs across all four shelves; persistent positive/negative cache")


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("CI-only genre fixture")
    if len(sys.argv) != 3 or sys.argv[1] not in ("serve", "verify", "verify-titles"):
        raise SystemExit("usage: smoke_genre_fixture.py serve|verify|verify-titles PROFILE")
    {"serve": serve, "verify": verify, "verify-titles": verify_titles}[sys.argv[1]](sys.argv[2])
