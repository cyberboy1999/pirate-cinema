"""Verify same-run desktop release artifacts before they can be published."""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

NAMES = {
    "windows-release": "Pirate-Cinema-Setup-{}-win-x64.exe",
    "linux-release": "Pirate-Cinema-{}-x86_64.AppImage",
    "flatpak-release": "Pirate-Cinema-{}-x86_64.flatpak",
}


def receipt(path, source, runtime=None):
    with path.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"name": path.name, "sha256": digest, "source": source, "runtime": runtime}


def candidate_tree(source, approval_path):
    root = Path(__file__).resolve().parents[1]
    excluded = approval_path.resolve().relative_to(root).as_posix()
    entries = subprocess.check_output(
        ["git", "ls-tree", "-r", "-z", "--full-tree", source], cwd=root,
    )
    return hashlib.sha256(b"\0".join(
        entry for entry in entries.split(b"\0")
        if entry and entry.split(b"\t", 1)[1] != excluded.encode("utf-8")
    )).hexdigest()


def verify(incoming, output, version, source, approval, tree, notices, *, include_flatpak=False, sources=None):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or not re.fullmatch(r"[a-f0-9]{40}", source):
        raise ValueError("Invalid release version or source commit")
    names = {group: template for group, template in NAMES.items()
             if include_flatpak or group != "flatpak-release"}
    sources = {group: source for group in names} if sources is None else sources
    if set(sources) != set(names) or any(not re.fullmatch(r"[a-f0-9]{40}", value) for value in sources.values()):
        raise ValueError("Invalid approved artifact sources")
    runtime = None
    if include_flatpak:
        runtime = approval.get("commit")
        evidence = approval.get("evidence")
        if not re.fullmatch(r"[a-f0-9]{64}", runtime or "") or not isinstance(evidence, str) or not evidence.strip():
            raise ValueError("Flatpak runtime approval is missing")
    for gate in ("windows_evidence", "appimage_evidence"):
        evidence = approval.get(gate)
        if not isinstance(evidence, str) or not evidence.strip():
            raise ValueError(f"Release acceptance is missing: {gate}")
    if approval.get("candidate_tree_sha256") != tree:
        raise ValueError("Acceptance belongs to a different candidate tree")
    if {entry.name for entry in incoming.iterdir()} != set(names):
        raise ValueError("Unexpected release artifact groups")

    records = []
    files = []
    for group, template in names.items():
        folder = incoming / group
        path = folder / template.format(version)
        metadata = folder / "provenance.json"
        if folder.is_symlink() or {entry.name for entry in folder.iterdir()} != {path.name, metadata.name}:
            raise ValueError(f"Unexpected files in {group}")
        if any(f.is_symlink() or not f.is_file() or not f.stat().st_size for f in (path, metadata)):
            raise ValueError(f"Missing, empty or linked file in {group}")
        record = receipt(path, sources[group], runtime if group == "flatpak-release" else None)
        if json.loads(metadata.read_text(encoding="utf-8")) != record:
            raise ValueError(f"Checksum or provenance mismatch in {group}")
        records.append(record)
        files.append(path)

    if notices.name != "THIRD_PARTY_NOTICES.md" or notices.is_symlink() or not notices.is_file() or not notices.stat().st_size:
        raise ValueError("Release notices are missing or invalid")
    records.append(receipt(notices, source))
    files.append(notices)
    output.mkdir()
    for path in files:
        shutil.copyfile(path, output / path.name)
    (output / "SHA256SUMS").write_text(
        "".join(f"{r['sha256']}  {r['name']}\n" for r in records), encoding="ascii"
    )
    (output / "BUILD_INFO.json").write_text(
        json.dumps({"assets": records, "acceptance": approval}, indent=2) + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    operation, *args = sys.argv[1:]
    source = os.environ["GITHUB_SHA"]
    if operation == "stamp":
        path = Path(args[0])
        record = receipt(path, source, args[1] if len(args) == 2 else None)
        path.with_name("provenance.json").write_text(json.dumps(record), encoding="utf-8")
    elif operation == "verify":
        incoming, output, approval = map(Path, args)
        verify(incoming, output, os.environ["GITHUB_REF_NAME"].removeprefix("v"),
               source, json.loads(approval.read_text(encoding="utf-8")),
               candidate_tree(source, approval), Path("THIRD_PARTY_NOTICES.md"))
    elif operation == "fingerprint":
        print(candidate_tree(source, Path(args[0])))
    else:
        raise ValueError(f"Unknown operation: {operation}")
