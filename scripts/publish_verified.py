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
    out = subprocess.check_output(["gh", *args], text=True, encoding="utf-8")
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


def optional_api(path):
    result = subprocess.run(["gh", "api", path], capture_output=True, text=True, encoding="utf-8")
    if result.returncode == 0:
        return json.loads(result.stdout)
    require("HTTP 404" in result.stderr, f"Unable to inspect GitHub resource: {path}")
    return None


def find_release(tag):
    published = optional_api(f"repos/{REPO}/releases/tags/{tag}")
    if published is not None:
        return published
    # The tag endpoint can omit drafts. Authenticated release listing includes them.
    pages = gh("api", "--paginate", "--slurp", f"repos/{REPO}/releases?per_page=100", json_result=True)
    matches = [item for page in pages for item in page if item.get("tag_name") == tag]
    require(len(matches) <= 1, f"Ambiguous release for {tag}")
    return matches[0] if matches else None


def ensure_tag(tag, source, create=False):
    ref_path = f"repos/{REPO}/git/ref/tags/{tag}"
    ref = optional_api(ref_path)
    if ref is None and create:
        gh("api", "--method", "POST", f"repos/{REPO}/git/refs",
           "-f", f"ref=refs/tags/{tag}", "-f", f"sha={source}")
        ref = optional_api(ref_path)
    require(ref is not None and ref.get("object", {}).get("type") == "commit"
            and ref["object"]["sha"] == source, f"Tag {tag} does not match the accepted source")


def release_assets(release_id):
    pages = gh("api", "--paginate", "--slurp",
               f"repos/{REPO}/releases/{release_id}/assets?per_page=100", json_result=True)
    return [asset for page in pages for asset in page]


def verify_remote(existing, tag, title, notes, expected, prerelease, *, complete):
    require(existing.get("tag_name") == tag and existing.get("name") == title
            and existing.get("body") == notes and existing.get("prerelease") == prerelease,
            f"Release metadata differs for {tag}")
    assets = release_assets(existing["id"])
    actual = {}
    for asset in assets:
        name = asset.get("name")
        require(name not in actual and name in expected, f"Unexpected or duplicate asset: {name}")
        require(asset.get("state") == "uploaded"
                and (asset.get("digest"), asset.get("size")) == expected[name],
                f"Remote asset differs from the accepted file: {name}")
        actual[name] = expected[name]
    if complete:
        require(actual == expected, "Release is missing accepted assets")
    return set(actual)


def release(tag, source, title, notes, files, prerelease=False):
    """Publish only after remote verification; resume a matching incomplete draft safely."""
    expected = {p.name: ("sha256:" + receipt(p, source)["sha256"], p.stat().st_size) for p in files}
    require(len(expected) == len(files), "Duplicate accepted asset names")
    notes_text = notes.read_text(encoding="utf-8")
    existing = find_release(tag)
    ensure_tag(tag, source, create=existing is None)
    if existing is None:
        args = ["release", "create", tag, "--repo", REPO, "--verify-tag", "--draft",
                "--title", title, "--notes-file", str(notes), "--latest=false"]
        if prerelease:
            args.append("--prerelease")
        gh(*args)
        existing = find_release(tag)
        require(existing is not None and existing.get("draft") is True, "Draft release was not created")
    if not existing.get("draft"):
        verify_remote(existing, tag, title, notes_text, expected, prerelease, complete=True)
        print(f"Verified existing {tag}")
        return
    uploaded = verify_remote(existing, tag, title, notes_text, expected, prerelease, complete=False)
    missing = [str(p) for p in files if p.name not in uploaded]
    if missing:
        gh("release", "upload", tag, "--repo", REPO, *missing)
    draft = find_release(tag)
    require(draft is not None and draft.get("draft") is True and draft["id"] == existing["id"],
            "Draft changed before verification")
    ensure_tag(tag, source)
    verify_remote(draft, tag, title, notes_text, expected, prerelease, complete=True)
    gh("release", "edit", tag, "--repo", REPO, "--draft=false",
       "--latest=false" if prerelease else "--latest")
    published = find_release(tag)
    require(published is not None and not published.get("draft") and published["id"] == draft["id"],
            "Publication did not complete")
    ensure_tag(tag, source)
    verify_remote(published, tag, title, notes_text, expected, prerelease, complete=True)
    if not prerelease:
        latest = gh("api", f"repos/{REPO}/releases/latest", json_result=True)
        require(latest.get("id") == published["id"], "Published release is not Latest")
    print(f"Published {tag} from {source}")



def public_build_info(output, source, run_id, runtime, tree, jobs):
    """Publish only structured build evidence, not free-form acceptance notes."""
    path = output / "BUILD_INFO.json"
    verified = json.loads(path.read_text(encoding="utf-8"))["assets"]
    report = {"source": source, "run_id": run_id, "flatpak_runtime": runtime,
              "candidate_tree_sha256": tree,
              "jobs": {job["name"]: job["conclusion"] for job in sorted(jobs, key=lambda j: j["name"])
                       if job["name"] in STABLE_JOBS}, "assets": verified}
    path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")
    sums = output / "SHA256SUMS"
    with sums.open("a", encoding="ascii", newline="\n") as stream:
        stream.write(f"{receipt(path, source)['sha256']}  {path.name}\n")
    return path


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
        build_info = public_build_info(output, source, run_id, approval["commit"], tree, jobs)
        stable_files += [output / "SHA256SUMS", output / "THIRD_PARTY_NOTICES.md", build_info]
        print("Exact three stable artifacts verified.")
        if args.publish:
            release(f"v{version}", source, f"Pirate Cinema {version}", notes, stable_files)


if __name__ == "__main__":
    main()
