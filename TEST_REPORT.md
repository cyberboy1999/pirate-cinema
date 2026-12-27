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
