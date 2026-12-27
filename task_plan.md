# Linux stabilization

- [x] Protect the NTFS worktree and establish a Linux branch combining public main and the published 1.0.1 source.
- [x] P0. Compare available profiles and reproduce a separate bottleneck in a controlled fixture. The pre-reset profile was unavailable.
- [x] P1. Verify diagnostic process sampling and WebView timing on the release-equivalent source.
- [ ] P2. Record numerical acceptance criteria before changing measured bottlenecks. Repeat the same test at least three times per configuration.
- [x] P3. Build, validate and run the Flatpak. Verify sandbox dependencies and test portal grants and staged profile import.
- [ ] P4. Exercise AppImage and Flatpak on CachyOS, older-glibc Linux where available, and recheck Windows on a real Windows environment.
- [ ] P5. Integrate CI metadata, verify package checksums and licensing, prepare bilingual notes and local commits. Release publication requires owner confirmation.

## Latest checkpoint

- P0: a cached-poster bottleneck was reproduced on a controlled fixture. The available profile and old WebKit cache are preserved for comparison, but cannot prove the cause in the deleted pre-reset profile.
- P1: process sampling, clock-aligned WebView events, SQLite audits, cold runs, warm starts, and runtime reports are implemented.
- P2: the on-demand poster path meets the controlled XWayland preparation, frame, timer, startup and RSS thresholds. Repeat the large-catalog run in Flatpak Wayland and investigate its frame pacing.
- P3/P4: both Linux packages build. CachyOS GUI startup, Flatpak older-userspace startup, portal grant behavior and the two-session buffer probe passed. Finish owner-facing migration, true version upgrade, playback coverage and Windows regression.
- P5: artifacts, checksums, build provenance, Download Center coverage, licenses and bilingual notes are available locally. Integration into public main and release publication remain gated.
