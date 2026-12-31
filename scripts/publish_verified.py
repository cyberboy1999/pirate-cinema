"""Publish the exact accepted Actions artifacts, never a rebuild of unseen bytes."""
import argparse
import json
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path

from release_assets import NAMES, candidate_tree, receipt, verify

ROOT = Path(__file__).resolve().parents[1]
APPROVAL = ROOT / "packaging/flatpak/release-runtime.json"
REPO = "cyberboy1999/pirate-cinema"
WINDOWS_JOBS = {"quality", "windows-ffmpeg", "windows"}
APPIMAGE_JOBS = {"quality", "linux", "arch-smoke"}
FLATPAK_JOBS = {"quality", "flatpak"}
STABLE_JOBS = WINDOWS_JOBS | APPIMAGE_JOBS | FLATPAK_JOBS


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
    require(all(outcome in ("success", "skipped") for outcome in actual.values()),
            "Unexpected failed job")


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
    source = approval["source"]
    run_id = str(approval["run_id"])
    require(bool(re.fullmatch(r"[a-f0-9]{40}", source or "")), "Invalid source commit")
    require(bool(re.fullmatch(r"[0-9]+", run_id)), "Invalid run ID")
    for key in ("windows_sha256", "appimage_sha256", "flatpak_sha256", "commit"):
        require(bool(re.fullmatch(r"[a-f0-9]{64}", approval[key] or "")),
                "Invalid acceptance checksum or runtime")
    subprocess.run(["git", "merge-base", "--is-ancestor", source, "HEAD"], cwd=ROOT, check=True)
    # The acceptance commit may only record receipts; no source or note changes.
    tree = candidate_tree(source, APPROVAL)
    require(candidate_tree("HEAD", APPROVAL) == tree,
            "Publication source differs from the accepted candidate")
    data = gh("api", f"repos/{REPO}/actions/runs/{run_id}", json_result=True)
    jobs = gh("api", f"repos/{REPO}/actions/runs/{run_id}/jobs?per_page=100", json_result=True)["jobs"]
    check_run(data, jobs, run_id, source, STABLE_JOBS)
    version = tomllib.loads((ROOT / "desktop-rust/Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    notes = ROOT / f"docs/RELEASE_{version}.md"
    notices = ROOT / "THIRD_PARTY_NOTICES.md"
    for file in (notes, notices):
        require(file.read_bytes() == subprocess.check_output(["git", "show", f"{source}:{file.relative_to(ROOT).as_posix()}"], cwd=ROOT),
                "Release notes or notices differ from the accepted stable source")
    checksums = {"windows-release": "windows_sha256", "linux-release": "appimage_sha256",
                 "flatpak-release": "flatpak_sha256"}
    with tempfile.TemporaryDirectory(prefix="pirate-cinema-publish-") as temp:
        p = Path(temp)
        incoming = p / "incoming"
        incoming.mkdir()
        for group, template in NAMES.items():
            gh("run", "download", run_id, "--repo", REPO, "--name", group, "--dir", str(incoming / group))
            require(receipt(incoming / group / template.format(version), source)["sha256"] == approval[checksums[group]],
                    f"Stable asset differs from the accepted checksum: {group}")
        output = p / "publish"
        verify(incoming, output, version, source, approval, tree, notices, include_flatpak=True)
        stable_files = [output / template.format(version) for template in NAMES.values()]
        stable_files += [output / "SHA256SUMS", output / "THIRD_PARTY_NOTICES.md"]
        print("Exact three stable artifacts verified.")
        if args.publish:
            release(f"v{version}", source, f"Pirate Cinema {version}", notes, stable_files)


if __name__ == "__main__":
    main()
