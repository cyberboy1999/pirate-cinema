import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from publish_verified import APPIMAGE_JOBS, WINDOWS_JOBS, QA_JOBS, REPO, STABLE_JOBS, check_qa, check_run
from release_assets import receipt


class AcceptedPublishTests(unittest.TestCase):
    def test_only_required_successful_jobs_and_exact_source(self):
        source = "a" * 40
        run = {"id": 123, "head_sha": source, "status": "completed",
               "event": "workflow_dispatch", "path": ".github/workflows/release.yml",
               "head_repository": {"full_name": REPO}}
        jobs = [{"name": name, "conclusion": "success"} for name in STABLE_JOBS]
        jobs.append({"name": "flatpak", "conclusion": "failure"})
        check_run(run, jobs, "123", source, STABLE_JOBS)
        linux_jobs = [{"name": name, "conclusion": "success"} for name in APPIMAGE_JOBS]
        linux_jobs += [{"name": "windows", "conclusion": "failure"}, {"name": "flatpak", "conclusion": "failure"}]
        check_run(run, linux_jobs, "123", source, APPIMAGE_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, linux_jobs, "123", source, WINDOWS_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs, "123", "b" * 40, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs, "123", source, QA_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs + [{"name": "extra", "conclusion": "failure"}],
                      "123", source, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(dict(run, status="in_progress"), jobs, "123", source, STABLE_JOBS)

    def test_qa_receipt_checksum_and_warning_fail_closed(self):
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            artifact = folder / "Pirate-Cinema-QA-1.0.2-x86_64.flatpak"
            artifact.write_bytes(b"prototype")
            source, runtime = "a" * 40, "b" * 64
            record = receipt(artifact, source, runtime)
            approval = {"qa_source": source, "qa_runtime": runtime, "qa_sha256": record["sha256"]}
            (folder / "provenance.json").write_text(json.dumps(record))
            (folder / "SHA256SUMS").write_text(f"{record['sha256']}  {artifact.name}\n")
            (folder / "QA-README.md").write_text("QA only, CVE-2026-125674 and CVE-2026-145196")
            self.assertEqual(len(check_qa(folder, "1.0.2", approval)), 4)
            with self.assertRaises(ValueError):
                check_qa(folder, "1.0.2", dict(approval, qa_sha256="c" * 64))
            (folder / "QA-README.md").write_text("No warning")
            with self.assertRaises(ValueError):
                check_qa(folder, "1.0.2", approval)


if __name__ == "__main__":
    unittest.main()
