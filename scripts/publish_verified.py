"""Publish the exact accepted Actions artifacts, never a rebuild of unseen bytes."""
import argparse
import json
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path

from release_assets import candidate_tree, receipt, verify

ROOT = Path(__file__).resolve().parents[1]
APPROVAL = ROOT / "packaging/flatpak/release-runtime.json"
REPO = "cyberboy1999/pirate-cinema"
WINDOWS_JOBS = {"quality", "windows-ffmpeg", "windows"}
APPIMAGE_JOBS = {"quality", "linux", "arch-smoke"}
STABLE_JOBS = WINDOWS_JOBS | APPIMAGE_JOBS
QA_JOBS = {"quality", "flatpak"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def gh(*args, json_result=False):
    out = subprocess.check_output(["gh", *args], text=True)
    return json.loads(out) if json_result else out


def check_run(data, jobs, run_id, source, required):
    require(str(data.get("id")) == run_id and data.get("head_sha") == source,
            "Unexpected run identity or source")
    require(data.get("status") == "completed" and data.get("event") == "workflow_dispatch"
            and data.get("path") == ".github/workflows/release.yml"
            and data.get("head_repository", {}).get("full_name") == REPO,
            "Run is not a completed release workflow in this repository")
    actual = {j["name"]: j["conclusion"] for j in jobs}
    require(all(actual.get(name) == "success" for name in required),
            "Required build or quality job did not pass")
    allowed_failures = ({"flatpak", "windows"} if required == APPIMAGE_JOBS else
                        {"flatpak"} if required == STABLE_JOBS else set())
    require(all(outcome in ("success", "skipped") or name in allowed_failures
                for name, outcome in actual.items()), "Unexpected failed job")


def check_qa(folder, version, approval):
    name = f"Pirate-Cinema-QA-{version}-x86_64.flatpak"
    expected = {name, "provenance.json", "SHA256SUMS", "QA-README.md"}
    require({p.name for p in folder.iterdir()} == expected,
            "Unexpected Flatpak QA files")
    require(all(p.is_file() and not p.is_symlink() and p.stat().st_size
                for p in folder.iterdir()), "Missing or linked Flatpak QA file")
    artifact = folder / name
    record = receipt(artifact, approval["qa_source"], approval["qa_runtime"])
    require(json.loads((folder / "provenance.json").read_text()) == record
            and record["sha256"] == approval["qa_sha256"], "Flatpak QA receipt mismatch")
    require((folder / "SHA256SUMS").read_text().split() == [record["sha256"], name],
            "Flatpak QA checksum list does not match")
    notes = (folder / "QA-README.md").read_text()
    require(all(text in notes for text in ("QA", "CVE-2026-125674", "CVE-2026-145196")),
            "Required experimental runtime warnings are missing")
    return [folder / v for v in (name, "SHA256SUMS", "provenance.json", "QA-README.md")]


def release(tag, source, title, notes, files, prerelease=False):
    # Idempotently accept an existing release only when its assets and tag match.
    result = subprocess.run(["gh", "api", f"repos/{REPO}/releases/tags/{tag}"],
                            capture_output=True, text=True)
    if result.returncode == 0:
        existing = json.loads(result.stdout)
        ref = gh("api", f"repos/{REPO}/git/ref/tags/{tag}", json_result=True)
        expected = {p.name: "sha256:" + receipt(p, source)["sha256"] for p in files}
        actual = {a["name"]: a.get("digest") for a in existing["assets"]}
        require(ref["object"]["sha"] == source and actual == expected
                and existing["prerelease"] == prerelease and not existing["draft"],
                f"Existing release {tag} differs from accepted assets")
        print(f"Verified existing {tag}")
        return
    require("HTTP 404" in result.stderr, f"Unable to check release {tag}")
    # An absent release and an already-existing tag require a separate investigation.
    ref = subprocess.run(["gh", "api", f"repos/{REPO}/git/ref/tags/{tag}"],
                         capture_output=True, text=True)
    require(ref.returncode != 0 and "HTTP 404" in ref.stderr, f"Unexpected existing tag {tag}")
    args = ["release", "create", tag, "--repo", REPO, "--target", source,
            "--title", title, "--notes-file", str(notes),
            "--latest=false" if prerelease else "--latest"]
    if prerelease:
        args.append("--prerelease")
    gh(*args, *(str(p) for p in files))
    print(f"Published {tag} from {source}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--publish", action="store_true", help="Create the validated releases")
    args = parser.parse_args()
    approval = json.loads(APPROVAL.read_text())
    stable, appimage, qa = approval["windows_source"], approval["appimage_source"], approval["qa_source"]
    windows_run, appimage_run, qa_run = (str(approval[k]) for k in ("windows_run_id", "appimage_run_id", "qa_run_id"))
    for value in (stable, appimage, qa):
        require(bool(re.fullmatch(r"[a-f0-9]{40}", value)), "Invalid source commit")
        subprocess.run(["git", "merge-base", "--is-ancestor", value, "HEAD"], cwd=ROOT, check=True)
    for value in (windows_run, appimage_run, qa_run):
        require(bool(re.fullmatch(r"[0-9]+", value)), "Invalid run ID")
    for value in (approval["windows_sha256"], approval["appimage_sha256"],
                  approval["qa_sha256"], approval["qa_runtime"]):
        require(bool(re.fullmatch(r"[a-f0-9]{64}", value)), "Invalid acceptance checksum")
    version = tomllib.loads((ROOT / "desktop-rust/Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    # Separate retries are allowed only when the production application and
    # AppImage packaging inputs are unchanged between the accepted source trees.
    allowed = {".github/workflows/release.yml", "packaging/flatpak/build.sh",
               "scripts/publish_verified.py", "tests/installer-config.test.mjs",
               "tests/test_publish_verified.py", "scripts/release_assets.py",
               "tests/test_release_assets.py"}
    for older in (appimage, qa):
        changed = subprocess.check_output(["git", "diff", "--name-only", older, stable], cwd=ROOT, text=True).splitlines()
        require(set(changed) <= allowed, "Different application or stable packaging sources")
    for run_id, source, required in ((windows_run, stable, WINDOWS_JOBS),
                                     (appimage_run, appimage, APPIMAGE_JOBS), (qa_run, qa, QA_JOBS)):
        data = gh("api", f"repos/{REPO}/actions/runs/{run_id}", json_result=True)
        jobs = gh("api", f"repos/{REPO}/actions/runs/{run_id}/jobs?per_page=100", json_result=True)["jobs"]
        check_run(data, jobs, run_id, source, required)
    notes = ROOT / f"docs/RELEASE_{version}.md"
    notices = ROOT / "THIRD_PARTY_NOTICES.md"
    for file in (notes, notices):
        require(file.read_bytes() == subprocess.check_output(["git", "show", f"{stable}:{file.relative_to(ROOT)}"], cwd=ROOT),
                "Release notes or notices differ from the accepted stable source")
    with tempfile.TemporaryDirectory(prefix="pirate-cinema-publish-") as temp:
        p = Path(temp)
        incoming = p / "incoming"
        incoming.mkdir()
        for group, run_id in (("windows-release", windows_run), ("linux-release", appimage_run)):
            gh("run", "download", run_id, "--repo", REPO, "--name", group, "--dir", str(incoming / group))
        for group, name, key in (("windows-release", f"Pirate-Cinema-Setup-{version}-win-x64.exe", "windows_sha256"),
                                  ("linux-release", f"Pirate-Cinema-{version}-x86_64.AppImage", "appimage_sha256")):
            require(receipt(incoming / group / name, stable)["sha256"] == approval[key],
                    "Stable asset differs from the accepted checksum")
        output = p / "publish"
        verify(incoming, output, version, stable, approval, candidate_tree(stable, APPROVAL), notices,
               sources={"windows-release": stable, "linux-release": appimage})
        qa_dir = p / "qa"
        gh("run", "download", qa_run, "--repo", REPO, "--name", "flatpak-qa", "--dir", str(qa_dir))
        qa_files = check_qa(qa_dir, version, approval)
        stable_files = [output / n for n in (f"Pirate-Cinema-Setup-{version}-win-x64.exe",
                        f"Pirate-Cinema-{version}-x86_64.AppImage", "SHA256SUMS", "THIRD_PARTY_NOTICES.md")]
        print("Exact stable and experimental QA artifacts verified.")
        if args.publish:
            release(f"v{version}-flatpak-qa", qa, f"Pirate Cinema {version} Flatpak QA (experimental)",
                    qa_dir / "QA-README.md", qa_files, prerelease=True)
            release(f"v{version}", stable, f"Pirate Cinema {version}", notes, stable_files)


if __name__ == "__main__":
    main()
