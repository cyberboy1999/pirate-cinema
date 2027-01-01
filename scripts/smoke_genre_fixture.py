"""Loopback-only owned synthetic metadata for the exact installed GUI check."""
import json
import os
import pathlib
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

CATALOGS = {
    "/catalog/movie/top/genre=Action.json": ("movie", "Action", 1),
    "/catalog/series/top/genre=Drama.json": ("series", "Drama", 2),
    "/catalog/movie/top/genre=Sci-Fi.json": ("movie", "Sci-Fi", 3),
    "/catalog/series/top/genre=Reality-TV.json": ("series", "Reality-TV", 4),
    "/catalog/movie/top/genre=Comedy.json": ("movie", "Comedy", 5),
}


def payload(kind, genre, group):
    return {"metas": [{
        "id": f"tt{group:02d}{index:05d}", "type": kind, "name": f"QA {genre} {index:02d}",
        "genres": [genre], "releaseInfo": "2025"
    } for index in range(1, 21)]}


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

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path not in CATALOGS:
                self.send_error(404)
                return
            with log.open("a", encoding="ascii") as out:
                out.write(self.path + "\n")
            kind, genre, group = CATALOGS[self.path]
            if genre == "Action":
                time.sleep(2.5)
            if genre == "Comedy":
                time.sleep(1.5)
            data = json.dumps(payload(kind, genre, group)).encode("ascii")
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
    assert sorted(paths) == sorted(CATALOGS), f"Unexpected owned genre request counts: {paths}"
    print("PASS: exactly five owned genre metadata HTTP requests; no repeat on Home/cache")


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("CI-only genre fixture")
    if len(sys.argv) != 3 or sys.argv[1] not in ("serve", "verify"):
        raise SystemExit("usage: smoke_genre_fixture.py serve|verify PROFILE")
    (serve if sys.argv[1] == "serve" else verify)(sys.argv[2])
