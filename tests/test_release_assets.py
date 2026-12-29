import json
import tempfile
import unittest
from pathlib import Path

from scripts.release_assets import NAMES, receipt, verify


class ReleaseAssetsTest(unittest.TestCase):
    def test_exact_assets_and_fail_closed(self):
        source, runtime = "a" * 40, "b" * 64
        approval = {
            "commit": runtime, "evidence": "Reviewed both backports",
            "windows_evidence": "FileIO and DPI accepted", "appimage_evidence": "Patched host verified",
            "candidate_tree_sha256": "e" * 64,
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            incoming, output = root / "incoming", root / "publish"
            notices = root / "THIRD_PARTY_NOTICES.md"
            notices.write_text("Test notices", encoding="utf-8")
            def validate(gate=approval, sha=source, tree="e" * 64):
                verify(incoming, output, "1.0.2", sha, gate, tree, notices)
            for group, template in NAMES.items():
                folder = incoming / group
                folder.mkdir(parents=True)
                path = folder / template.format("1.0.2")
                path.write_bytes(group.encode())
                stamp = receipt(path, source, runtime if group == "flatpak-release" else None)
                (folder / "provenance.json").write_text(json.dumps(stamp), encoding="utf-8")
            for gate, sha in (({}, source), (dict(approval, windows_evidence=None), source),
                              (dict(approval, appimage_evidence=None), source), (approval, "c" * 40),
                              (dict(approval, commit="d" * 64), source)):
                with self.assertRaises(ValueError):
                    validate(gate, sha)
                self.assertFalse(output.exists())
            with self.assertRaisesRegex(ValueError, "different candidate tree"):
                validate(tree="f" * 64)
            self.assertFalse(output.exists())
            extra = incoming / "flatpak-release" / "qa.flatpak"
            extra.write_bytes(b"qa")
            with self.assertRaises(ValueError):
                validate()
            extra.unlink()
            path = incoming / "windows-release" / NAMES["windows-release"].format("1.0.2")
            path.write_bytes(b"changed")
            with self.assertRaises(ValueError):
                validate()
            path.write_bytes(b"windows-release")
            validate()
            self.assertEqual({p.name for p in output.iterdir()},
                             {name.format("1.0.2") for name in NAMES.values()}
                             | {"SHA256SUMS", "BUILD_INFO.json", notices.name})
            self.assertIn(notices.name, (output / "SHA256SUMS").read_text())
