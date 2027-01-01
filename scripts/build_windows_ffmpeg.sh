#!/usr/bin/env bash
# Build the Windows FFmpeg runtime and its accompanying source archive.
set -euo pipefail

script=$(realpath "$0")
mkdir -p "$1"
output=$(realpath "$1")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cross=x86_64-w64-mingw32-
prefix="$work/prefix"
sources="$work/ffmpeg-sources"
mkdir -p "$sources/licenses" "$work/build"
export LC_ALL=C SOURCE_DATE_EPOCH=1795148300
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"

if [[ ${FFMPEG_MINGW_BIN:-} ]]; then
    export PATH="$FFMPEG_MINGW_BIN:$PATH"
fi

fetch() {
    printf 'Fetching %s\n' "$1" >&2
    curl --fail --silent --show-error --location --retry 3 --retry-all-errors --connect-timeout 20 --max-time 120 --output "$2" "$1"
}

cd "$sources"
fetch https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz ffmpeg-9.1.tar.xz
fetch https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz.asc ffmpeg-9.1.tar.xz.asc
fetch https://ffmpeg.org/ffmpeg-devel.asc ffmpeg-devel.asc
echo '1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433  ffmpeg-9.1.tar.xz' | sha256sum --check
mkdir -m 700 "$work/keyring"
gpg --homedir "$work/keyring" --batch --import ffmpeg-devel.asc
gpg --homedir "$work/keyring" --batch --export FCF986EA15E6E293A5644F10B4322F04D67658D8 > "$work/ffmpeg.gpg"
gpgv --keyring "$work/ffmpeg.gpg" ffmpeg-9.1.tar.xz.asc ffmpeg-9.1.tar.xz

archive_commit() {
    local project=$1 repo=$2 commit=$3
    git init --quiet "$work/$project"
    git -C "$work/$project" fetch --quiet --depth=1 "$repo" "$commit"
    test "$(git -C "$work/$project" rev-parse FETCH_HEAD)" = "$commit"
    git -C "$work/$project" archive --format=tar --prefix="$project/" "$commit" | gzip -n > "$project.tar.gz"
    printf '%s %s\n' "$project" "$commit" >> SOURCE_COMMITS
}
archive_commit x264 https://github.com/mirror/x264.git 0480cb05fa188d37ae87e8f4fd8f1aea3711f7ee
archive_commit nv-codec-headers https://github.com/FFmpeg/nv-codec-headers.git ced4f8eba3ba5dd431932cba17928f0dffdaeb2b
sha256sum ffmpeg-9.1.tar.xz x264.tar.gz nv-codec-headers.tar.gz > SHA256SUMS
cp -- "$script" build.sh

{
    "${cross}gcc" --version
    nasm --version
    pkg-config --version
    dpkg-query -W '*mingw*' 2>/dev/null || true
} > BUILD_TOOLS
for package in gcc-mingw-w64-base mingw-w64-x86-64-dev; do
    for root in /usr/share/doc "${FFMPEG_MINGW_BIN:+$FFMPEG_MINGW_BIN/../share/doc}"; do
        if [[ -f "$root/$package/copyright" ]]; then
            cp "$root/$package/copyright" "licenses/$package-copyright"
            break
        fi
    done
done
for archive in ffmpeg-9.1.tar.xz x264.tar.gz nv-codec-headers.tar.gz; do
    tar -xf "$archive" -C "$work/build"
done
jobs=${FFMPEG_BUILD_JOBS:-4}
cd "$work/build/x264"
./configure --host=x86_64-w64-mingw32 --cross-prefix="$cross" --prefix="$prefix" \
    --enable-static --disable-cli --disable-lavf --disable-swscale --disable-avs --disable-opencl
make -j"$jobs"
make install
cp COPYING "$sources/licenses/x264-COPYING"

cd "$work/build/nv-codec-headers"
make PREFIX="$prefix" install
cp README "$sources/licenses/nv-codec-headers-README"

cd "$work/build/ffmpeg-9.1"
./configure --arch=x86_64 --target-os=mingw32 --enable-cross-compile --cross-prefix="$cross" \
    --disable-autodetect --disable-shared --enable-static --disable-debug --disable-doc \
    --disable-ffplay --disable-ffprobe --enable-gpl --enable-version3 --enable-libx264 \
    --enable-schannel --enable-ffnvcodec --enable-nvenc --pkg-config=pkg-config \
    --pkg-config-flags=--static --extra-ldflags=-static
cp ffbuild/config.mak "$sources/FFMPEG_CONFIG"
cp COPYING.GPLv3 LICENSE.md "$sources/licenses/"
make -j"$jobs"
cp ffmpeg.exe "$output/"
tar -czf "$output/FFmpeg-SOURCE.tar.gz" -C "$work" ffmpeg-sources
(cd "$output"; sha256sum ffmpeg.exe FFmpeg-SOURCE.tar.gz > SHA256SUMS)
