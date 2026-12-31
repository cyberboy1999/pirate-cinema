import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from publish_verified import REPO, STABLE_JOBS, check_run


class AcceptedPublishTests(unittest.TestCase):
    def test_exact_source_and_all_three_platforms_required(self):
        source = "a" * 40
        run = {"id": 123, "head_sha": source, "status": "completed",
               "event": "workflow_dispatch", "path": ".github/workflows/release.yml",
               "head_repository": {"full_name": REPO}}
        jobs = [{"name": name, "conclusion": "success"} for name in STABLE_JOBS]
        check_run(run, jobs, "123", source, STABLE_JOBS)
        for platform in ("windows", "linux", "flatpak", "arch-smoke", "quality"):
            missing = [job for job in jobs if job["name"] != platform]
            failed = [dict(job, conclusion="failure") if job["name"] == platform else job for job in jobs]
            for bad in (missing, failed):
                with self.assertRaises(ValueError):
                    check_run(run, bad, "123", source, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs, "123", "b" * 40, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(run, jobs + [{"name": "extra", "conclusion": "failure"}],
                      "123", source, STABLE_JOBS)
        with self.assertRaises(ValueError):
            check_run(dict(run, status="in_progress"), jobs, "123", source, STABLE_JOBS)


if __name__ == "__main__":
    unittest.main()
