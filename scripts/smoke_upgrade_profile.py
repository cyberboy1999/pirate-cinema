"""An exact synthetic pre-upgrade history/collection in a stable-initialized database."""
import hashlib
import json
import os
import pathlib
import sqlite3
import sys
from contextlib import closing

SETTINGS = {"onboarding_complete": True, "close_to_tray": False, "language": "en",
            "cover_mode": "generated", "buffer_limit_mib": 256}
START = "2026-12-31T12:00:00Z"
NAME = "owned-fixture.mp4"
POSITION = 6
DURATION = 40


def check(profile, mode, snapshot):
    profile = pathlib.Path(profile)
    settings = json.loads((profile / "settings.json").read_text(encoding="utf-8"))
    assert all(settings.get(key) == value for key, value in SETTINGS.items()), "profile settings changed"
    owned = (profile / "owned-fixture.hash").read_text(encoding="ascii").strip()
    assert len(owned) == 40 and all(c in "0123456789abcdef" for c in owned), "invalid owned fixture hash"
    db_path = profile / "history.sqlite"
    # The published stable app must have initialized the actual schema. Never
    # create a replacement database in a verifier or silently fill in a table.
    with closing(sqlite3.connect(db_path.resolve().as_uri() + "?mode=" + ("rw" if mode == "prepare" else "ro"), uri=True)) as db, db:
        assert db.execute("PRAGMA quick_check").fetchone() == ("ok",), "profile database corrupt"
        library = db.execute("SELECT title FROM engine_library WHERE hash=?", (owned,)).fetchone()
        assert library == ("Owned fixture",), "owned library entry missing"
        payload = db.execute("SELECT bytes FROM fx_torrent_metadata WHERE hash=?", (owned,)).fetchone()
        assert payload and payload[0], "owned torrent metadata missing"
        digest = hashlib.sha256(payload[0]).hexdigest()
        if mode == "prepare":
            db.execute("INSERT INTO media_file_history (torrent_hash,file_index,file_name,file_path,first_played_at,playback_timecode,playback_duration,is_watched,last_played_at,launch_count) VALUES (?,1,?,NULL,?,?,?,0,?,1)",
                       (owned, NAME, START, POSITION, DURATION, START))
            db.execute("INSERT INTO media_collections (torrent_hash,list_name,added_at) VALUES (?,'favorites',?)", (owned, START))
        rows = db.execute("SELECT file_name,file_path,first_played_at,playback_timecode,playback_duration,is_watched,last_played_at,launch_count FROM media_file_history WHERE torrent_hash=? AND file_index=1", (owned,)).fetchall()
        assert len(rows) == 1, "exact history entry missing or duplicated"
        name, file_path, first, position, duration, watched, last, launches = rows[0]
        assert (name, first, watched) == (NAME, START, 0), "history identity, first-played or watched flag changed"
        favorites = db.execute("SELECT added_at FROM media_collections WHERE torrent_hash=? AND list_name='favorites'", (owned,)).fetchall()
        assert favorites == [(START,)], "favorite marker missing or duplicated"
        if mode in ("prepare", "installed"):
            assert (file_path, position, duration, last, launches) == (None, POSITION, DURATION, START, 1), "pre-upgrade playback state changed"
        else:
            assert 4 <= position <= 20 and duration >= 30 and launches >= 2, "resumed playback not persisted"
    expected = {"settings": settings, "hash": owned, "metadata_sha256": digest}
    snapshot = pathlib.Path(snapshot)
    if mode == "prepare":
        with snapshot.open("x", encoding="utf-8") as out:
            json.dump(expected, out)
    else:
        assert json.loads(snapshot.read_text(encoding="utf-8")) == expected, "settings, owned hash or cached torrent bytes changed"
    return POSITION if mode != "resumed" else position


def main():
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("CI-only upgrade profile")
    if len(sys.argv) != 4 or sys.argv[1] not in ("prepare", "installed", "resumed"):
        raise SystemExit("usage: smoke_upgrade_profile.py prepare|installed|resumed PROFILE SNAPSHOT")
    print(check(sys.argv[2], sys.argv[1], sys.argv[3]), flush=True)


if __name__ == "__main__":
    main()
