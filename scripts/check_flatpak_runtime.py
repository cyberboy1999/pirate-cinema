#!/usr/bin/env python3
"""Verify the effective GStreamer stack in the finished Flatpak runtime."""

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path


VERSION = "1.28.10"
PLUGIN_DIR = "/app/lib/gstreamer-1.0"
SCANNER = "/app/libexec/gstreamer-1.0/gst-plugin-scanner"
ENVIRONMENT = {"GST_PLUGIN_SYSTEM_PATH_1_0": PLUGIN_DIR,
               "GST_PLUGIN_PATH_1_0": PLUGIN_DIR,
               "GST_PLUGIN_SCANNER_1_0": SCANNER}
PLUGINS = {
    "tsdemux": "libgstmpegtsdemux.so", "h264parse": "libgstvideoparsersbad.so",
    "hlsdemux2": "libgstadaptivedemux2.so", "avdec_h264": "libgstlibav.so",
    "avdec_aac": "libgstlibav.so", "aacparse": "libgstaudioparsers.so",
    "qtdemux": "libgstisomp4.so", "matroskademux": "libgstmatroska.so",
    "decodebin3": "libgstplayback.so", "souphttpsrc": "libgstsoup.so",
    "pulsesink": "libgstpulseaudio.so", "glimagesink": "libgstopengl.so",
    "av1dec": "libgstaom.so", "vp9dec": "libgstvpx.so", "opusdec": "libgstopus.so",
}


def check_plugin(output, filename):
    versions = re.findall(r"^\s*Version\s+(\S+)\s*$", output, re.MULTILINE)
    files = re.findall(r"^\s*Filename\s+(\S+)\s*$", output, re.MULTILINE)
    if versions != [VERSION] or files != [f"{PLUGIN_DIR}/{filename}"]:
        raise ValueError(f"Unexpected effective GStreamer plugin: {filename}")


def check_linkage(output):
    libraries = re.findall(r"^\s*(libgst\S+)\s+=>\s+(\S+)", output, re.MULTILINE)
    if ("not found" in output or not any(name.startswith("libgstreamer-1.0.so") for name, _ in libraries)
            or any(not path.startswith("/app/lib/") for _, path in libraries)):
        raise ValueError("Missing or mixed runtime GStreamer libraries")


def verify_runtime():
    for key, value in ENVIRONMENT.items():
        if os.environ.get(key) != value:
            raise ValueError(f"Incorrect or missing {key}; system plugin fallback must be disabled")
    if not Path(SCANNER).is_file():
        raise ValueError("Missing bundled GStreamer plugin scanner")
    with tempfile.TemporaryDirectory(prefix="pc-gst-check-") as temp:
        env = dict(os.environ, LC_ALL="C", GST_REGISTRY_1_0=f"{temp}/registry.bin")

        def run(*args):
            return subprocess.check_output(args, env=env, text=True, timeout=60)

        if f"GStreamer {VERSION}" not in run("/app/bin/gst-inspect-1.0", "--version"):
            raise ValueError("Incorrect bundled GStreamer core version")
        for element, filename in PLUGINS.items():
            check_plugin(run("/app/bin/gst-inspect-1.0", element), filename)
            print(f"{element}: {VERSION} from /app", flush=True)
        if "Total count: 0 blacklisted files" not in run("/app/bin/gst-inspect-1.0", "-b"):
            raise ValueError("Some bundled GStreamer plugins failed to load")
        for target in ("/app/bin/gst-inspect-1.0", f"{PLUGIN_DIR}/libgstmpegtsdemux.so",
                       f"{PLUGIN_DIR}/libgstvideoparsersbad.so",
                       "/usr/libexec/webkit2gtk-4.1/WebKitWebProcess"):
            check_linkage(run("/usr/bin/ldd", target))
        print("Bundled codec and WebKit dynamic-link checks passed; GUI playback still requires acceptance.")


if __name__ == "__main__":
    try:
        verify_runtime()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        sys.exit(f"Flatpak security check failed: {error}")
