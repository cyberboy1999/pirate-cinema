import json
import pathlib
import sqlite3
import tempfile
import unittest
from contextlib import closing

from scripts.smoke_upgrade_profile import check, SETTINGS


class UpgradeProfileTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.profile = pathlib.Path(self.temp.name)
        self.snapshot = self.profile / "expected.json"
        self.owned = "a" * 40
        (self.profile / "owned-fixture.hash").write_text(self.owned)
        (self.profile / "settings.json").write_text(json.dumps(SETTINGS))
        with closing(sqlite3.connect(self.profile / "history.sqlite")) as db, db:
            db.executescript("""
                CREATE TABLE engine_library(hash TEXT PRIMARY KEY,title TEXT NOT NULL);
                CREATE TABLE fx_torrent_metadata(hash TEXT PRIMARY KEY,bytes BLOB NOT NULL);
                CREATE TABLE media_file_history(torrent_hash TEXT,file_index INTEGER,file_name TEXT,file_path TEXT,first_played_at TEXT,playback_timecode INTEGER,playback_duration INTEGER,is_watched INTEGER,last_played_at TEXT,launch_count INTEGER,PRIMARY KEY(torrent_hash,file_index));
                CREATE TABLE media_collections(torrent_hash TEXT,list_name TEXT,added_at TEXT,PRIMARY KEY(torrent_hash,list_name));
            """)
            db.execute("INSERT INTO engine_library VALUES (?,?)", (self.owned, "Owned fixture"))
            db.execute("INSERT INTO fx_torrent_metadata VALUES (?,?)", (self.owned, b"owned synthetic metadata"))

    def edit(self, sql):
        with closing(sqlite3.connect(self.profile / "history.sqlite")) as db, db:
            db.execute(sql)

    def test_exact_upgrade_and_resume(self):
        self.assertEqual(check(self.profile, "prepare", self.snapshot), 6)
        self.assertEqual(check(self.profile, "installed", self.snapshot), 6)
        with self.assertRaises(AssertionError):
            check(self.profile, "resumed", self.snapshot)
        self.edit("UPDATE media_file_history SET playback_timecode=8,launch_count=2,last_played_at='2027-01-01',file_path='owned-fixture.mp4',is_watched=1")
        self.assertEqual(check(self.profile, "resumed", self.snapshot), 8)
        with self.assertRaises(AssertionError):
            check(self.profile, "installed", self.snapshot)

    def test_watched_transition_and_identity_are_strict(self):
        check(self.profile, "prepare", self.snapshot)
        self.edit("UPDATE media_file_history SET is_watched=1")
        with self.assertRaisesRegex(AssertionError, "watched_expected=0, watched_actual=1"):
            check(self.profile, "installed", self.snapshot)
        self.edit("UPDATE media_file_history SET is_watched=0")
        check(self.profile, "installed", self.snapshot)
        self.edit("UPDATE media_file_history SET playback_timecode=8,launch_count=2,last_played_at='2027-01-01',file_path='owned-fixture.mp4'")
        with self.assertRaisesRegex(AssertionError, "watched_expected=1, watched_actual=0"):
            check(self.profile, "resumed", self.snapshot)
        self.edit("UPDATE media_file_history SET is_watched=1")
        check(self.profile, "resumed", self.snapshot)
        self.edit("UPDATE media_file_history SET first_played_at='2027-01-01'")
        with self.assertRaisesRegex(AssertionError, "first_played_matches=False"):
            check(self.profile, "resumed", self.snapshot)

    def test_resume_requires_updated_path_progress_and_launch_count(self):
        check(self.profile, "prepare", self.snapshot)
        self.edit("UPDATE media_file_history SET is_watched=1,playback_timecode=8,launch_count=2,last_played_at='2027-01-01'")
        with self.assertRaisesRegex(AssertionError, "path_matches_fixture=False"):
            check(self.profile, "resumed", self.snapshot)
        self.edit("UPDATE media_file_history SET file_path='owned-fixture.mp4',playback_timecode=NULL")
        with self.assertRaisesRegex(AssertionError, "position_actual=None"):
            check(self.profile, "resumed", self.snapshot)
        self.edit("UPDATE media_file_history SET playback_timecode=8,launch_count=1")
        with self.assertRaisesRegex(AssertionError, "launches_actual=1"):
            check(self.profile, "resumed", self.snapshot)

    def test_fails_when_settings_history_and_collection_change(self):
        check(self.profile, "prepare", self.snapshot)
        (self.profile / "settings.json").write_text(json.dumps(dict(SETTINGS, buffer_limit_mib=512)))
        with self.assertRaisesRegex(AssertionError, "settings"):
            check(self.profile, "installed", self.snapshot)
        (self.profile / "settings.json").write_text(json.dumps(SETTINGS))
        self.edit("UPDATE fx_torrent_metadata SET bytes=X'00'")
        with self.assertRaisesRegex(AssertionError, "cached torrent"):
            check(self.profile, "installed", self.snapshot)
        self.edit("DELETE FROM media_collections")
        with self.assertRaisesRegex(AssertionError, "favorite"):
            check(self.profile, "installed", self.snapshot)
        self.edit("DELETE FROM media_file_history")
        with self.assertRaisesRegex(AssertionError, "history"):
            check(self.profile, "installed", self.snapshot)

    def test_never_creates_missing_stable_db(self):
        (self.profile / "history.sqlite").unlink()
        with self.assertRaises(sqlite3.OperationalError):
            check(self.profile, "prepare", self.snapshot)
        self.assertFalse((self.profile / "history.sqlite").exists())


if __name__ == "__main__":
    unittest.main()
