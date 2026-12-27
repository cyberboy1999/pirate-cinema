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
git -C "$root" archive "$revision" desktop-rust packaging/flatpak build/icon.png public/favicon.png LICENSE THIRD_PARTY_NOTICES.md > "$stage/source.tar"
git -C "$root" show "$revision:packaging/flatpak/$app.json" > "$stage/$app.json"
git -C "$root" show "$revision:desktop-rust/Cargo.toml" > "$stage/Cargo.toml"
version="$(python3 -c 'import sys,tomllib; print(tomllib.load(open(sys.argv[1],"rb"))["package"]["version"])' "$stage/Cargo.toml")"

shared_commit=34add58f536223b780a3c9f077980cdaa51fc81f
curl -fsSL "https://codeload.github.com/flathub/shared-modules/tar.gz/$shared_commit" -o "$stage/shared-modules.tar.gz"
echo "8e1c356d1c20a5e94cf7fe0c59887c69fdd7e779dda8a3c7199898ac246d4472  $stage/shared-modules.tar.gz" | sha256sum -c
tar -xf "$stage/shared-modules.tar.gz" --strip-components=1 -C "$stage/shared-modules"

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

bundle="Pirate-Cinema-$version-x86_64.flatpak"
flatpak build-bundle --arch=x86_64 "$output/repo" "$output/$bundle" "$app" master
(cd "$output" && sha256sum "$bundle" > SHA256SUMS)
