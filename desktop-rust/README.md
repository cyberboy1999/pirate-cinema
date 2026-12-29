# Pirate Cinema Desktop

The Windows and Linux application uses Rust and Dioxus Desktop, embedded FX-Torrent, and ArtPlayer with hls.js. FX-Torrent serves the selected file over a read-only loopback HTTP Range endpoint. FFmpeg prepares HLS in memory. Torrent pieces and HLS share a media-buffer budget of up to 1536 MiB across active sessions. A seek can request an evicted piece again. Closing playback releases its buffers and stops FFmpeg. **Save file** explicitly writes the original video to a folder you choose.

SQLite holds the library, torrent metadata and per-file viewing history. Settings and cached artwork stay in the local profile. Public metadata providers and an optional Torznab service support discovery. The LAN remote pairs with the active player through a QR code and a revocable token on a trusted network.

## Build and test

Run from the repository root with Rust stable and the [platform dependencies](../README.md#installation). The [release workflow](../.github/workflows/release.yml) records the Windows toolchain and Linux development packages. Add `--offline` to Cargo checks once the locked dependencies are available locally.

```sh
cargo fmt --manifest-path desktop-rust/Cargo.toml -- --check
cargo test --locked --manifest-path desktop-rust/Cargo.toml --all-targets --all-features
cargo clippy --locked --manifest-path desktop-rust/Cargo.toml --all-targets --all-features -- -D warnings
cargo run --locked --manifest-path desktop-rust/Cargo.toml --bin pirate-cinema
cargo build --locked --release --manifest-path desktop-rust/Cargo.toml --bin pirate-cinema
```

For the large Range test, set `PC_FX_LARGE_FIXTURE` to an absolute path to your own MP4 larger than 1536 MiB. Set `PC_FX_TWO_SESSIONS=1` to exercise two sessions under the same budget.

```sh
cargo test --locked --manifest-path desktop-rust/Cargo.toml --lib fx_stream::tests::large_owned_fixture_streams_and_refetches_evicted_bytes -- --exact --ignored --nocapture
```

## Packaging

- **Windows NSIS.** Stage `pirate-cinema.exe`, `ffmpeg/ffmpeg.exe`, `vc_redist.x64.exe`, `README.md`, `LICENSE`, `THIRD_PARTY_NOTICES.md` and `FX-Torrent-LICENSE` from `patches/fx-torrent/LICENSE`. Use the checksums in the release workflow for FFmpeg, VC++ Runtime and NSIS. Run `python scripts/check_nsis_locale.py <path-to-makensis>` before invoking `installer.nsi`; the workflow shows its required `/D` arguments. Test installation and updates in an isolated Windows Sandbox.
- **Linux AppImage.** Use `packaging/build-appimage.sh` with the checksum-pinned `linuxdeploy`, GTK plugin and `appimagetool` from the release workflow. The package uses the host FFmpeg, GTK3, WebKitGTK 4.1 and GStreamer codecs.
- **Linux Flatpak.** See the [local packaging and XWayland QA guide](../packaging/flatpak/README.md).

Keep installers, build output and runtime profiles outside Git.

## Profile and migration

Windows uses `%LOCALAPPDATA%\Pirate Cinema`. Linux uses `$XDG_DATA_HOME/Pirate Cinema` or `~/.local/share/Pirate Cinema` when `XDG_DATA_HOME` is unset. An existing `portable-data` directory beside the executable selects a portable profile. Use `PIRATE_CINEMA_DATA_DIR` to point test runs at a separate profile.

First-run migration imports supported data from the earlier Electron and Rust profiles without modifying the source files. A marker prevents repeated imports. `PIRATE_CINEMA_ELECTRON_PROFILE` and `PIRATE_CINEMA_PROTOTYPE_PROFILE` let migration tests supply fixture paths. Existing `rqbit` data remains available for legacy migration and the local search index. The FX-Torrent playback buffer lives in memory.
