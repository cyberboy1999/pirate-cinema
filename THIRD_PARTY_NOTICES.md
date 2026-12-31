# Third-party notices

Pirate Cinema includes and invokes third-party software. The notices below identify
the principal code and binaries used by the current Windows and Linux packages; each
component remains governed by its own license.

## FX-Torrent

- Version: 0.10.3, linked into the Rust desktop application.
- License: Apache-2.0.
- Project/source: https://github.com/yoep/fx-torrent
- Cargo package: https://crates.io/crates/fx-torrent/0.10.3
- The package uses the locally patched source in `desktop-rust/patches/fx-torrent`.

## FFmpeg

- Version: FFmpeg 9.1 for Windows x64, built from the upstream signed release.
- License: GNU General Public License v3.0.
- Corresponding source, dependency pins, build configuration, checksums and license notices are installed in `ffmpeg/FFmpeg-SOURCE.tar.gz`.
- Build recipe: `scripts/build_windows_ffmpeg.sh`.
- FFmpeg: https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz
- x264: https://github.com/mirror/x264/commit/0480cb05fa188d37ae87e8f4fd8f1aea3711f7ee
- NVENC headers: https://github.com/FFmpeg/nv-codec-headers/commit/ced4f8eba3ba5dd431932cba17928f0dffdaeb2b

The AppImage uses the distribution-provided FFmpeg. The Flatpak invokes FFmpeg
and ffprobe from the GNOME 51 runtime for the new QA candidate. See `/usr/manifest.json` and
`/usr/share/licenses` in that runtime for its exact sources and license files.

## Flatpak dependencies

- GStreamer 1.28.10, including core, plugins-base, plugins-good, plugins-bad,
  plugins-ugly and gst-libav (LGPL family, individual plugin licenses apply).
  The Flatpak recipe pins the upstream source archives and SHA-256 hashes,
  preserves the Freedesktop SDK libav registry patch, and installs COPYING
  files under `/app/share/licenses`. Sources: https://gstreamer.freedesktop.org/src/.

- xdotool's libxdo (v3.20211022.1, BSD-3-Clause). The manifest pins the
  source archive and installs its COPYRIGHT notice.
- libayatana-appindicator, libayatana-indicator, ayatana-ido and
  libdbusmenu (LGPL family). Versions and corresponding sources are
  specified by the pinned Flathub shared-modules recipe, along with its
  copyright and patch history.

## Microsoft Visual C++ Redistributable

- Version: 14.44.35211.0 (x64).
- Official Microsoft payload: `VC_redist.x64.exe`.
- License: Microsoft Software License Terms displayed and accepted by its installer.
- SHA-256: `cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b`.

## Development-only Electron and JavaScript packages

- Electron 43.4.0 is retained for the retired desktop implementation and
  development compatibility; it is not staged in the Rust release packages.
- JavaScript package names, versions and resolved sources are recorded in
  `package.json` and `pnpm-lock.yaml`. They are development/test dependencies
  unless explicitly identified elsewhere in this notice.

## Rust desktop packages

The production Rust desktop package versions and sources are recorded in
`desktop-rust/Cargo.lock`. Its principal libraries are Dioxus Desktop,
rusqlite/SQLite, ureq, image, rfd and tray-icon/muda. These packages are
distributed under their respective MIT, Apache-2.0 or SQLite public-domain
terms; their upstream license metadata is retained in the Cargo registry and
linked from `desktop-rust/Cargo.lock`.

The application embeds ArtPlayer 5.4.0 (MIT) and hls.js for its WebView2
playback controls. ArtPlayer source and license:
https://github.com/zhw2590582/ArtPlayer/tree/v5.4.0. The vendored
`desktop-rust/assets/artplayer.js` SHA-256 is
`f1db1fa3406aa6d41baa7c554749429a8e79f99d56a794bde23345eb9c07573f`.

## Ponytail

- Instruction package by Dietrich Gebert, commit
  `2ed6c52c9d7e5e56942508591085fd45dea277d3`
- License: MIT
- Included license: `.agents/skills/ponytail/LICENSE`
- Source: https://github.com/DietrichGebert/ponytail

## Impeccable

- Design skill by Paul Bakaus, version 4.8.0, commit
  `df3a4abe7d0840d5f60324812c432e00b66a4e75`
- License: Apache-2.0
- Included license and notices: `.agents/skills/impeccable/LICENSE`,
  `.agents/skills/impeccable/NOTICE.md`
- Source: https://github.com/pbakaus/impeccable
- The `ios.md` and `android.md` platform references are derived from ehmo's
  `platform-design-skills` (MIT): https://github.com/ehmo/platform-design-skills
- The engine binary is downloaded and checksum-verified at first run into
  `~/.impeccable/bin`; it is not committed or included in release packages.
  This is development tooling, not part of the installed application payload.

## Frontend Design skill

- Codex-focused port by dobromirdikov, commit
  `983119775a936d123df9fbfbc3821bdee5bb58fd`
- Derived from Anthropic's `frontend-design` skill in
  https://github.com/anthropics/claude-plugins-official
- License: Apache-2.0
- Included license and notice: `.agents/skills/frontend-design/LICENSE`,
  `.agents/skills/frontend-design/NOTICE.md`
- Source: https://github.com/dobromirdikov/codex-frontend-design-skill
- Instruction-only development tooling; not part of the installed application
  payload.

## Metadata and artwork

- `public/pirate-cinema-logo.png` is derived from a user-provided third-party
  logo. It is not covered by Pirate Cinema's source-code license, and Pirate
  Cinema is not affiliated with or endorsed by The Pirate Bay.

Pirate Cinema does not claim ownership of the projects, trademarks or works
listed above.
