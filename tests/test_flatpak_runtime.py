import json
from pathlib import Path
import unittest

from scripts.check_flatpak_runtime import check_linkage, check_plugin, ENVIRONMENT, VERSION


class FlatpakRuntimeTest(unittest.TestCase):
    def test_plugin_must_be_fixed_and_from_app(self):
        info = f"Plugin Details:\n  Filename  /app/lib/gstreamer-1.0/libgstvideoparsersbad.so\n  Version  {VERSION}\n"
        check_plugin(info, "libgstvideoparsersbad.so")
        for output in (info.replace(VERSION, "1.28.6"), info.replace("/app/lib", "/usr/lib"),
                       info.replace("libgstvideoparsersbad.so", "libother.so"), "", info + "  Version 1.28.6\n"):
            with self.assertRaises(ValueError):
                check_plugin(output, "libgstvideoparsersbad.so")

    def test_core_and_webkit_must_not_link_runtime_gstreamer(self):
        valid = "libgstreamer-1.0.so.0 => /app/lib/libgstreamer-1.0.so.0 (0x123)\nlibgstvideo-1.0.so.0 => /app/lib/libgstvideo-1.0.so.0 (0x456)\n"
        check_linkage(valid)
        for output in (valid.replace("/app/lib/libgstvideo", "/usr/lib/libgstvideo"), "", valid + "libgstbad.so => not found\n"):
            with self.assertRaises(ValueError):
                check_linkage(output)

    def test_manifest_builds_full_pinned_stack_and_excludes_system_plugins(self):
        recipe = json.loads(Path("packaging/flatpak/io.github.cyberboy1999.PirateCinema.json").read_text())
        self.assertEqual(recipe["runtime-version"], "51")
        self.assertEqual([m["name"] for m in recipe["modules"][:6]],
                         ["gstreamer", "gst-plugins-base", "gst-plugins-good", "gst-plugins-bad", "gst-plugins-ugly", "gst-libav"])
        for module in recipe["modules"][:6]:
            source = module["sources"][0]
            self.assertTrue(source["url"].endswith(f"-{VERSION}.tar.xz"))
            self.assertRegex(source["sha256"], r"^[0-9a-f]{64}$")
        for name, value in ENVIRONMENT.items():
            self.assertIn(f"--env={name}={value}", recipe["finish-args"])
