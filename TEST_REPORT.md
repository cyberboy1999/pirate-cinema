# Linux stabilization test report

## CachyOS baseline

- Linux 7.3.11-zen1-2-zen, glibc 2.44, GTK 3.24.52, WebKitGTK 2.54.6, RTX 4060 with NVIDIA 620.85.02.
- The available native SQLite profile passes integrity_check. It contains one library row, one per-file history row, one metadata row, zero collection rows and a 47,849-byte cached poster. Its RuTor search index is 51,269,150 bytes. This is not a verified copy of the pre-reset profile.
- Published AppImage v1.0.1 SHA-256 is `71338642df862462e6722805c81fa6dc45676cc38ac57c16b846042ceb57e625`. Initial startup smoke used the extracted AppRun under XWayland with networking isolated. Process sampling observed the main process and both WebKit processes. Controlled shutdown, playback and scroll measurements are separate checks.
- Initial Rust formatting passed. The first sandboxed unit run reached 76 passed, 6 failed, and 5 ignored. All six failures were denied loopback sockets. Retry the identical locked offline suite with loopback available.

## Controlled catalog acceptance criteria

The 600-card fixture (30 generated 256×256 PNG files, each reused by 20 cards) reproduced a 639 ms synchronous library preparation and 35 ms scroll frame p95 on the first diagnostic run. Source inspection identified per-card synchronous disk reads, base64 encoding and SQLite calls on the UI thread. The removed pre-reset profile remains unavailable, so this finding only establishes a bottleneck on the controlled fixture.

Before changing that workload, require the median library preparation time across three runs to fall below 160 ms, the UI timing p95 during repeated scrolling to stay at or below 20 ms, and the frame p95 to stay at or below 35 ms. Compare with identical app settings, fixture, backend and window size. Also require no increase of more than 10% in comparable median peak process-tree RSS or first-frame time.

## GNOME 50 runtime

The installed x86_64 SDK reported GTK 3.24.52, WebKitGTK 4.1 API version 2.54.4 and GStreamer 1.26.11. The matching runtime supplies FFmpeg and ffprobe 7.1.3, the libx264 and AAC encoders and GStreamer H.264/AAC support with the normal codecs extension. Use these runtime binaries directly. The SDK supplies NASM for the Rust build. It lacks libxdo and Ayatana, which are built by the manifest.

## Interim performance measurements

CachyOS under XWayland. Results below are the median of the indicated successful instrumented runs. Frame interval and timer delay are medians of the per-run p95 values. RSS is the sum of sampled process RSS and can count shared pages more than once.

| Synthetic 600-card catalog | Baseline (3 runs) | Optimized (2 runs) |
| --- | ---: | ---: |
| First WebView frames | 1072.4 ms | 387.3 ms |
| Library preparation | 610.3 ms | 54.6 ms |
| Scroll frame interval p95 | 35.0 ms | 33.5 ms |
| Scroll UI timer delay p95 | 19.0 ms | 16.5 ms |
| Peak process-tree RSS | 603.6 MiB | 453.3 MiB |

One optimized synthetic run and three optimized small-profile runs emitted Rust startup events but did not reach WebView timing within 13 seconds. Those runs are excluded from the table and require investigation. They prevent passing startup acceptance on the available evidence. The two successful optimized synthetic measurements are preliminary.

Across three published AppImage startup samples per variant, median peak process-tree RSS was 427.3 MiB with the same library in a fresh profile and 477.2 MiB with the available profile copy. Median main-process CPU over the eight-second sample was 2.4% and 2.3% of one CPU, respectively. These startup samples had no frame instrumentation.

## Verification to date

- Locked offline Rust suite with isolated loopback on the instrumented v1.0.1 source: 82 library tests and 12 desktop tests passed, with 8 ignored. All seven JavaScript controller files passed.
- The AppImage migration unit test passed independently. It covers the SQLite catalog, copied settings, rejection of a repeated import, rejection of invalid input and preservation of the existing profile.
- The GNOME 50 runtime probed a generated video with AVC and two AAC audio tracks, sought to five seconds, selected the second audio track and produced an HLS playlist and segments.
- Desktop and AppStream metadata validation passed. The first Flatpak package build reached SDK setup but this host rejected the rofiles-fuse mount; the build now uses flatpak-builder's file-copy mode.
