#!/usr/bin/env bash
set -euo pipefail

root="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
revision="$(git -C "$root" rev-parse --verify "${2:-HEAD}^{commit}")"
output="$(mkdir -p "${1:?provide an output directory on a native Linux filesystem}" && realpath "$1")"
app=io.github.cyberboy1999.PirateCinema
case "$(stat -f -c %T "$output")" in
  fuseblk|ntfs|ntfs3|smb2|cifs)
    echo "The Flatpak build directory needs a native Linux filesystem" >&2
    exit 1
    ;;
esac
stage="$(mktemp -d "$output/stage.XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT

mkdir "$stage/shared-modules"
git -C "$root" archive "$revision" desktop-rust packaging/flatpak scripts/check_flatpak_runtime.py scripts/check_flatpak_hls.py build/icon.png public/favicon.png LICENSE THIRD_PARTY_NOTICES.md > "$stage/source.tar"
git -C "$root" show "$revision:packaging/flatpak/$app.json" > "$stage/$app.json"
git -C "$root" show "$revision:packaging/flatpak/gst-libav-codecs-cache.patch" > "$stage/gst-libav-codecs-cache.patch"
git -C "$root" show "$revision:desktop-rust/Cargo.toml" > "$stage/Cargo.toml"
version="$(python3 -c 'import sys,tomllib; print(tomllib.load(open(sys.argv[1],"rb"))["package"]["version"])' "$stage/Cargo.toml")"

shared_commit=34add58f536223b780a3c9f077980cdaa51fc81f
curl -fsSL "https://codeload.github.com/flathub/shared-modules/tar.gz/$shared_commit" -o "$stage/shared-modules.tar.gz"
echo "8e1c356d1c20a5e94cf7fe0c59887c69fdd7e779dda8a3c7199898ac246d4472  $stage/shared-modules.tar.gz" | sha256sum -c
tar -xf "$stage/shared-modules.tar.gz" --strip-components=1 -C "$stage/shared-modules"
python3 - "$stage/shared-modules/libayatana-appindicator/libayatana-appindicator-gtk3.json" <<'PYTHON'
import json
from pathlib import Path
import sys

path = Path(sys.argv[1])
recipe = json.loads(path.read_text())
for item in [recipe, *recipe["modules"]]:
    if not isinstance(item, dict):
        continue
    name = item["name"]
    # GNUInstallDirs can default to lib64 in CI; Flatpak's pkg-config
    # search paths expect packaged modules under /app/lib.
    if item.get("buildsystem") in ("cmake", "cmake-ninja"):
        opts = item.setdefault("config-opts", [])
        opts[:] = [opt for opt in opts if not opt.startswith("-DCMAKE_INSTALL_LIBDIR")]
        opts.append("-DCMAKE_INSTALL_LIBDIR=lib")
    cleanup = item.get("cleanup", [])
    if "/share" in cleanup:
        cleanup[cleanup.index("/share")] = "/share/libayatana-indicator"
    item.setdefault("post-install", []).append(
        f"install -Dm644 COPYING* -t /app/share/licenses/{name}"
    )
path.write_text(json.dumps(recipe, indent=2) + "\n")
PYTHON


lock_sum="$(git -C "$root" show "$revision:desktop-rust/Cargo.lock" | sha256sum | cut -d ' ' -f1)"
archive="$output/cargo-vendor-$lock_sum.tar"
if [[ ! -f "$archive" ]]; then
  mkdir "$stage/vendor-source"
  tar -xf "$stage/source.tar" -C "$stage/vendor-source" desktop-rust
  (
    cd "$stage/vendor-source/desktop-rust"
    mkdir -p .cargo
    cargo vendor --locked vendor > .cargo/config.toml
    cargo metadata --locked --offline --format-version 1 >/dev/null
    tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
      -cf "$stage/cargo-vendor.tar" .cargo/config.toml vendor
  )
  mv "$stage/cargo-vendor.tar" "$archive"
fi
ln "$archive" "$stage/cargo-vendor.tar"

builder="${FLATPAK_BUILDER:-flatpak-builder}"
"$builder" --disable-rofiles-fuse --arch=x86_64 --state-dir="$output/builder-state" --repo="$output/repo" \
  "$stage/build" "$stage/$app.json"

# Check the finished /app against Platform, not just against the build SDK.
mapfile -t gst_env < <(python3 -c 'import json,sys; print("\n".join(arg for arg in json.load(open(sys.argv[1]))["finish-args"] if arg.startswith("--env=GST_")))' "$stage/$app.json")
flatpak build --runtime --readonly "${gst_env[@]}" "$stage/build" /app/bin/pirate-cinema-gst-check
flatpak build --runtime --readonly "${gst_env[@]}" "$stage/build" /app/bin/pirate-cinema-gst-smoke

bundle="Pirate-Cinema-$version-x86_64.flatpak"
flatpak build-bundle --arch=x86_64 "$output/repo" "$output/$bundle" "$app" master
(cd "$output" && sha256sum "$bundle" > SHA256SUMS)
