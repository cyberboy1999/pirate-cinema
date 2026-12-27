"""Retain license and notice files from the exact Cargo vendor snapshot."""

from pathlib import Path
import shutil
import sys

vendor, destination = map(Path, sys.argv[1:])
for crate in sorted(vendor.iterdir()):
    if not crate.is_dir():
        continue
    for notice in sorted(crate.iterdir()):
        if notice.name.upper().startswith(
            ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")
        ):
            if notice.is_file():
                relative = Path(crate.name) / notice.name
                target = destination / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(notice, target)
