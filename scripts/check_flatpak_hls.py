#!/usr/bin/env python3
"""Exercise the bundled MPEG-TS and HLS stack on generated video and silence."""

import functools
import http.server
from pathlib import Path
import subprocess
import tempfile
import threading


def run(*args):
    subprocess.run(args, check=True, timeout=30)


def main():
    with tempfile.TemporaryDirectory(prefix="pc-owned-hls-") as name:
        folder = Path(name)
        run("/usr/bin/ffmpeg", "-hide_banner", "-loglevel", "error",
            "-f", "lavfi", "-i", "testsrc2=size=128x72:rate=15",
            "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-t", "3",
            "-c:v", "libx264", "-preset", "ultrafast", "-g", "15",
            "-keyint_min", "15", "-sc_threshold", "0", "-c:a", "aac",
            "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod",
            str(folder / "index.m3u8"))
        segments = sorted(folder.glob("*.ts"))
        if len(segments) < 2:
            raise RuntimeError("The synthetic HLS fixture has too few segments")
        run("/app/bin/gst-launch-1.0", "-q", "filesrc", f"location={segments[0]}",
            "!", "tsdemux", "name=d", "d.", "!", "queue", "!", "h264parse", "!",
            "avdec_h264", "!", "fakesink", "d.", "!", "queue", "!", "aacparse",
            "!", "avdec_aac", "!", "fakesink")
        print("MPEG-TS H.264 + silent AAC decoded to EOS", flush=True)
        requests = []

        class Handler(http.server.SimpleHTTPRequestHandler):
            def log_message(self, fmt, *args):
                if self.command == "GET":
                    requests.append(self.path)

        server = http.server.ThreadingHTTPServer(
            ("127.0.0.1", 0), functools.partial(Handler, directory=folder))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            run("/app/bin/gst-launch-1.0", "-q", "playbin3",
                f"uri=http://127.0.0.1:{server.server_port}/index.m3u8",
                "video-sink=fakesink", "audio-sink=fakesink")
            if "/index.m3u8" not in requests or not all("/" + f.name in requests for f in segments):
                raise RuntimeError("HLS playback did not retrieve every segment")
            print("HLS HTTP playback reached EOS, all segments requested", flush=True)
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    main()
