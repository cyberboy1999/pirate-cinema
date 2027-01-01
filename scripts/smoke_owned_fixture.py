import hashlib
import os
import pathlib
import socketserver
import sqlite3
import struct
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# Only disposable hosted runners may initialize this synthetic media profile.
if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise SystemExit("CI-only owned media fixture")
if len(sys.argv) < 3:
    raise SystemExit("usage: smoke_owned_fixture.py serve VIDEO PROFILE | verify PROFILE [resume]")
if sys.argv[1] == "verify":
    profile = pathlib.Path(sys.argv[2]).resolve()
    hash_value = (profile / "owned-fixture.hash").read_text(encoding="ascii").strip()
    with sqlite3.connect(profile / "history.sqlite") as db:
        row = db.execute(
            "SELECT playback_timecode, playback_duration, launch_count FROM media_file_history "
            "WHERE torrent_hash=? AND file_index=1 AND file_name=?", (hash_value, "owned-fixture.mp4")
        ).fetchone()
        assert db.execute("PRAGMA quick_check").fetchone() == ("ok",)
    assert row is not None, "missing playback history for exact FX file ID 1 (owned-fixture.mp4)"
    position, duration, launches = row
    assert duration is not None and duration >= 30, row
    if len(sys.argv) == 4 and sys.argv[3] == "resume":
        assert 4 <= position <= 20 and launches >= 2, row
    else:
        assert 4 <= position <= 12 and launches >= 1, row
    print(position, flush=True)
    raise SystemExit(0)
if len(sys.argv) != 4 or sys.argv[1] != "serve":
    raise SystemExit("invalid fixture arguments")
video = pathlib.Path(sys.argv[2]).resolve()
profile = pathlib.Path(sys.argv[3]).resolve()
if video.name != "owned-fixture.mp4" or (profile / "history.sqlite").exists():
    raise SystemExit("fixture must use the exact synthetic file and a fresh profile")
piece_size = 2 * 1024 * 1024
size = video.stat().st_size

def encode(value):
    if isinstance(value, bytes):
        return str(len(value)).encode() + b":" + value
    if isinstance(value, int):
        return b"i%de" % value
    return b"d" + b"".join(encode(k) + encode(v) for k, v in sorted(value.items())) + b"e"

class Seed(socketserver.StreamRequestHandler):
    def handle(self):
        handshake = self.rfile.read(68)
        if len(handshake) != 68 or handshake[28:48] != info_hash:
            return
        self.request.setsockopt(6, 1, 1)
        self.wfile.write(handshake[:20] + bytes(8) + info_hash + b"-PC0001-ownedfixtur" + bytes([self.server.peer_id]))
        self.reply(bytes([5]) + bitfield)
        self.reply(bytes([1]))
        try:
            with video.open("rb") as source:
                while header := self.rfile.read(4):
                    length, = struct.unpack(">I", header)
                    if length > 4096:
                        return
                    message = self.rfile.read(length)
                    if len(message) != 13 or message[0] != 6:
                        continue
                    index, offset, count = struct.unpack(">III", message[1:])
                    start = index * piece_size + offset
                    if count > 16384 or offset + count > piece_size or start + count > size:
                        return
                    source.seek(start)
                    self.reply(bytes([7]) + message[1:9] + source.read(count))
        except (BrokenPipeError, ConnectionResetError):
            return

    def reply(self, body):
        self.wfile.write(struct.pack(">I", len(body)) + body)

class Tracker(BaseHTTPRequestHandler):
    def do_GET(self):
        body = encode({b"interval": 10, b"peers": b"".join(bytes([127, 0, 0, 1]) + struct.pack(">H", peer.server_address[1]) for peer in peers)})
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

peers = [socketserver.ThreadingTCPServer(("127.0.0.1", 0), Seed) for _ in range(6)]
for index, peer in enumerate(peers):
    peer.daemon_threads = True
    peer.peer_id = 48 + index
tracker = ThreadingHTTPServer(("127.0.0.1", 0), Tracker)
announce = f"http://127.0.0.1:{tracker.server_port}/announce".encode()
with video.open("rb") as source:
    hashes = b"".join(hashlib.sha1(chunk).digest() for chunk in iter(lambda: source.read(piece_size), b""))
info = {b"length": size, b"name": video.name.encode(), b"piece length": piece_size,
        b"pieces": hashes, b"private": 1}
info_hash = hashlib.sha1(encode(info)).digest()
piece_count = len(hashes) // 20
bitfield = bytes([255] * (piece_count // 8))
if remainder := piece_count % 8:
    bitfield += bytes([(255 << (8 - remainder)) & 255])
metadata = encode({b"announce": announce, b"info": info})
profile.mkdir(parents=True, exist_ok=True)
with sqlite3.connect(profile / "history.sqlite") as db:
    db.execute("CREATE TABLE engine_library(hash TEXT PRIMARY KEY,title TEXT NOT NULL)")
    db.execute("CREATE TABLE fx_torrent_metadata(hash TEXT PRIMARY KEY,bytes BLOB NOT NULL)")
    db.execute("INSERT INTO engine_library VALUES (?, ?)", (info_hash.hex(), "Owned fixture"))
    db.execute("INSERT INTO fx_torrent_metadata VALUES (?, ?)", (info_hash.hex(), metadata))
(profile / "owned-fixture.hash").write_text(info_hash.hex(), encoding="ascii")
for peer in peers:
    threading.Thread(target=peer.serve_forever, daemon=True).start()
(profile / "owned-fixture.ready").touch()
print("READY", info_hash.hex(), tracker.server_port, flush=True)
tracker.serve_forever()
