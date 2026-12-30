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

## Wayland and AppImage upgrade checkpoint

- P2: Reject the deferred-poster experiment. Matched app measurements show no improvement. The Wayland frame-pacing investigation remains open.
- P4: The AppImage cross-version profile, owned playback, seek and normal close are verified. GUI profile transfer, Flatpak cross-version upgrade and Windows remain open.
- Status: **NOT READY**. Keep the existing Linux packages as local candidates pending the remaining gates.

## Flatpak upgrade checkpoint

- P2: The scroll driver and GTK scale probes did not reduce Wayland p95. No experimental UI or renderer changes are in the candidate.
- P4: The local historical-source Flatpak upgrade and the final Flatpak playback/seek/close case passed on Debian 12 userspace. A normal-session GUI profile transfer and Windows regression remain open.
- P5: Rechecked workflow metadata and candidate SHA-256. **NOT READY** remains the release decision.

## Native Wayland isolation checkpoint

- P2: The small-catalog, standalone GTK and minimal Dioxus/Wry controls and the Wayland protocol trace are complete. Native AppImage scroll p95 is 69–70 ms against the 35 ms gate. A native fix is unverified. A per-launch XWayland option is documented.
- P4: Automated and packaged Linux checks remain recorded. Follow the normal desktop chooser and Windows steps in TEST_REPORT.md to close the remaining manual gates.
- P5: Keep the verified local packages and SHA-256 files. **NOT READY**. No publication or remote Git actions.

## Wayland embedding checkpoint

- P2: The local WebView loading, embedding, timing transport and static index controls are complete. Native scroll acceptance remains open pending isolation within the Dioxus WebView setup or bootstrap.
- P4: The documented portal import and Windows regression still need an owner desktop and Windows environment, respectively.
- P5: Keep the verified candidate bundles and local documentation checkpoint. **NOT READY**.

## Native Wayland fix checkpoint

- P2: The 35 ms native scroll gate passes with Linux-only actual-backend selection in `10a3bf0`. XWayland timing is stable. Native first-frame and summed-RSS regressions are recorded and remain open.
- P4: Build and verify the adjusted packages, and retain prior package evidence in context. The ordinary chooser and Windows runs remain outstanding.
- P5: Keep the old packages and hashes available while verifying new artifacts separately. **NOT READY**.

- Rebuilt AppImage and Flatpak are available in `wayland-fixed-builds/candidate`. Frame p95 passes in both at 600 cards. Flatpak's UI timer remains above target, and native resource margins still require release-build comparison.

## Final package matrix checkpoint

- P2: All rebuilt Wayland and XWayland frame cases passed. Native startup, AppImage peak RSS and the 600-card native Flatpak timer remain outside the established margins.
- P4: Both package upgrade-copy, owned playback, seek and normal close checks are recorded, including Flatpak upgrade on Debian 12 userspace. Run the documented normal-session chooser and Windows scenarios when available.
- P5: New SHA-256, build provenance, package results and bilingual notes are in the local candidate directory. Linux and the overall release are **NOT READY**.

## Resource isolation checkpoint

- P2: The startup and PSS cost appears with an empty catalog and reproduces independently in standalone host WebKitGTK. Keep the existing thresholds. Record an explicit owner decision if an exception for the measured Linux candidate is accepted.
- P4: The ordinary desktop chooser import remains manual. Windows remains unverified.
- P5: Keep both verified package generations and their SHA-256 files. Linux and the overall release remain **NOT READY**.

## Owner decision checkpoint

- P2: The owner-approved exception covers the measured resource and UI timer deviations solely for the tested CachyOS 1.0.2 candidate. Historical thresholds remain in force as reference criteria.
- P4: Await the real portal chooser import, restart and helper verification. The Windows/NSIS check is outstanding.
- P5: SHA-256 and build provenance were checked. Linux and the overall release are **NOT READY**.

- The normal Linux chooser import and restart passed. **Linux READY for the tested CachyOS 1.0.2 candidate under the owner-approved exception. Overall NOT READY pending Windows/NSIS.**

## Windows integration checkpoint

Created codex/desktop-1.0.2-windows from the exported c13ed91 bundle. Carried over the two local RuTor changes from the 21635d0 worktree: release the search UI before background metadata and buffer compressed index reads. Both are shared code and require a Linux regression run for unified artifacts. Seven JS controller files passed. Windows Rust build and packaged acceptance are pending. Exported Linux artifacts retain their verified 10a3bf0 provenance. Overall NOT READY.

- Resume at the active Rust logs ../rc-102-test.log and ../rc-102-build.log. If interrupted, set CARGO_TARGET_DIR to the sibling rc-102-target, run cargo test --locked --offline --manifest-path desktop-rust/Cargo.toml, then cargo build --locked --offline --release --manifest-path desktop-rust/Cargo.toml --bin pirate-cinema. Package using release.yml with the verified 1.0.1 stage dependencies and the new executable. Run NSIS only inside Windows Sandbox because /D changes the path but installer registration and magnet association use shared registry keys. WindowsSandbox.exe is present. Use a synthetic playback profile in the guest.

- Collection order: review ../rc-102-build.log, ../rc-102-clippy.log and ../rc-102-range.log, then inspect ../rc-102-artifacts/SHA256SUMS and BUILD_INFO.txt. In an unlocked desktop, run the isolated Sandbox upgrade and playback plus the 50/600-card matrix. Do not treat successful startup of the exported Linux artifact as acceptance of the integrated source.

- Resume with ../rc-102-sandbox/upgrade.wsb in an accessible desktop session. If the guest starts but the logon script does not, inspect the guest and launch C:\PCInput\guest.ps1 through its normal PowerShell policy. Guest outputs are mapped to ../rc-102-sandbox/output. Follow with populated-profile preservation and the GUI matrix.

- Read ../rc-102-linux-test.log, ../rc-102-linux-clippy.log and ../rc-102-linux-build.log in that order. The running command chains all three with && and uses CARGO_TARGET_DIR=/mnt/z/ChatGPT/desktop-rust/profile/rc-102-linux-target. If interrupted, rerun cargo test --locked --offline --all-targets --all-features --manifest-path desktop-rust/Cargo.toml from this checkout in Ubuntu. A new Flatpak smoke needs GNOME Platform 50; this WSL installation reported only 49. Preserve the measured Windows and CachyOS packages.

## Acceptance on the returning desktop session

1. Launch the staged upgrade.wsb from the isolated rc-102-sandbox directory. Require guest transcript for both exact versions and a separate populated synthetic SQLite/settings/history comparison after restart. Keep the host installation and user profile outside the test.
2. In matched isolated Windows profiles, compare 1.0.1 and 1.0.2 with three paired runs at 50 and 600 cards. Record first frame and process-tree RSS (<=10% increase), p95 frame interval (<=35 ms) and p95 UI timer (<=20 ms).
3. Run owned playback on the candidate and record seek forward/back, second audio track, restart position and close. Capture Windows File I/O + process start/stop ETL scoped to this launch. Export via tracerpt, resolve file object names and process descendants, and inspect media writes on the C: volume. Count unresolved events and record WebView2/FFmpeg separately. The prior fx-etl-audit-v2.py hard-codes an old PID and path; use its procedure with the new trace values.
4. Check the rebuilt AppImage under real WSLg Wayland and XWayland. Native CachyOS and Flatpak GNOME 50 remain distinct acceptance checks.

- WSLg startup for the rebuilt AppImage is complete on both backends. Remaining Linux acceptance starts at real playback: trace whether the owned-torrent bridge serves HTTP 206 and a playable manifest in the isolated WebKit session before retrying seek/restart. Confirm GNOME Platform 50 and physical CachyOS separately. Windows Sandbox profile preservation, native ArtPlayer, 50/600 measurements and File I/O trace remain open.

- Next Linux GUI diagnostic: on the exact packaged figure, capture the in-app player DOM, WebKit network events for the local HLS URL and media/HLS.js errors immediately after the Play action. Compare with verified CLI Range/HLS, before any full seek/restart retry. GPU warnings alone do not account for the timeout. Windows, full Linux playback, CachyOS and Flatpak gates remain open.

- In a visible native session, open Media library → Owned fixture → owned-qa.mp4. Confirm the file row and use its Play button while recording the loopback /watch/ request and HLS.js/media error events. The last instrumented headless run did not reach Play, so no causal fix is justified. Release remains NOT READY.

- The combined Flatpak smoke passed both backend startup and frame checks. Run the separate 60-minute QA session and verify playback, restart and diagnostics before deciding readiness.

- Investigate the observed persistent playback stutter with opt-in seek and video metrics. Controlled native Wayland and X11 probes did not reproduce it. Keep the report open.
- Check compositor fullscreen transitions, scoped Wayland header sizing, and stage-specific FX-Torrent timeout diagnostics in the unified package.

- Unified local Flatpak built and checked for compact native Wayland header, fullscreen enter/exit, backward seek and XWayland scroll. A later real-session test should confirm sustained video presentation and the physical fullscreen controls. Keep the VPN-dependent timeout and reported stutter open until reproduced. Windows/NSIS remains separate.

- Track the confirmed physical frame-order defect. Correlate a consented native Wayland test-window recording with video callback pixel/PTS data to distinguish the compositor/display path from earlier stages. The isolated Xvfb and encoder controls do not reproduce the phone evidence. Do not mark the defect fixed or the candidate READY.

- Native and XWayland warmed seek comparisons are complete. Preserve the 23:54:49 snapshot. The remaining minimal capture step is selecting the isolated native Wayland test window in Spectacle, then recording through a visible jump with the parallel diagnostics. No renderer mitigation is verified. **NOT READY.**

- Compare the confirmed native Wayland KWin window capture with a matched capture under a process-local fallback renderer. The exact synchronization fault and mitigation remain unverified. Keep NOT READY.

- [ ] Verify a durable native Wayland playback repair. KDE window captures confirm the frame-order regression and suggest a process-local renderer workaround. See TEST_REPORT.md.

- [ ] Compare actual compositor frames from the prepared standalone control on both backends. Its runtime and startup are verified. See TEST_REPORT.md.

- [x] Record the standalone native Wayland window and compare with XWayland. Native Wayland regressed after the scheduled seek.
- [ ] Qualify the explicit per-app XWayland fallback for release acceptance, including actual frame order and usability.

- [x] Build Flatpak 8cc18e2 and verify both compatibility flags reach WebKit and play the owned fixture.
- [x] Verify actual XWayland frame order for the 8cc18e2 candidate.
- [ ] Verify sustained playback and full acceptance on an updated compatibility candidate.

- [x] Remove metadata lookup from foreground search and add acknowledgment.
- [ ] Verify the search and add changes through the packaged desktop UI.

- [x] Verify packaged RuTor GUI search/add/duplicate in an isolated Xvfb session.
- [x] Build, hash and verify Flatpak 8bd2486 and start the long fixture on XWayland.
- [ ] Complete the one 60-minute owner acceptance on the opt-in compatibility candidate.

- [x] Measure KDE frame extents and native GTK titlebar/input geometry.
- [x] Verify packaged startup, Range/206 and backward seek after FX prefetch change.

- [x] Verify current Flatpak backend socket availability without broadening permissions.
- [x] Restore preflight exclusion for active source and ignore stale Linux playback preparation results.

- Shared desktop backup metadata bounds and full automated regression complete. QA Flatpak 8dce684 verified, including isolated launch and copied upgrade fixture SQLite preservation. Next performance step: prepare matched clean and migrated synthetic 50/600-card profiles and run compare-profiles.sh under the same XWayland session and geometry. Linux release remains NOT READY pending the GStreamer runtime security gate and native Wayland presentation.

- Private Xvfb 50/600 comparison complete. Real KDE XWayland QA window was focused but white before UI timing. Next safe diagnostic: opt-in native window/App startup markers with same package inputs and matched Xvfb control. The prior manifest-network comparison was declined by automatic review; do not broaden access to work around it.

- Opt-in startup markers and matched control complete. Real KDE runs App's initial hook but does not reach the diagnostic future within 15 seconds. Next investigation is a bounded tray-return/App-render return observation and a QA-only bypass only if the tray boundary implicates it. No sandbox widening, no release readiness change.

- Tray and root render return markers rule out synchronous tray construction in the isolated KDE reproduction. Next diagnostic should separate Dioxus initial edits delivery/flush from event-loop polling. Keep loopback-only, omit credentials from logs, and retain stock tray behavior.

- Matched loopback socket observation complete. The next distinguishing check is a sanitized browser WebSocket outcome or network-process resolver result in the current sandbox, with no URL/session token collection and no proxy or network changes outside the QA process.

- Confirmed a QA-only KDE startup workaround: run flatpak-qa-f562822/compare-profiles.sh with QA_DIRECT_LOOPBACK=1 and the four prepared synthetic snapshots. Retain --unshare=network. Use the same candidate and renderer for both sides, and verify data as well as frame/timer and process-memory measurements. Do not treat this diagnostics result as a production proxy change or release readiness.

- Physical KDE profile matrix complete under the same isolated opt-in resolver. No frame p95 difference within pairs. The 600-card timer p95 was 21 ms on both profiles; the single 50-card peak PSS difference is not a reproducible regression claim. Torznab connection-test body limit verified in source and pending inclusion in a future package build.

- Consolidated source c9284e4 bundle and isolated tests complete. Latest 600-card timer p95 23/19 ms with matched history and settings, owned playback backward seek and close pass. Next bounded source-hardening item is the TvMazeProvider response reader. Runtime security and native presentation are still release gates.

- TVmaze fallback and shared catalog JSON cap completed and tested in source. Include the patch in the next package if another QA candidate is commissioned. Keep latest qualified package c9284e4 provenance separate from the source checkpoint. Windows/NSIS acceptance remains separate.

- Linux 1.0.2 compatibility path is explicit XWayland; owner deferred native frame-order work to the next release. Consolidated a282a3f Flatpak and synthetic XWayland entry smoke completed. Keep package QA-only pending a supported patched GStreamer runtime and document Windows/NSIS acceptance independently.

- Handoff Windows follow-up: inspect ../rc-102-handoff-fetch.log, ../rc-102-handoff-windows-test.log, ../rc-102-handoff-windows-clippy.log and ../rc-102-handoff-windows-build.log. Build from the other workspace directory with CARGO_HOME pointing to ../rc-102-handoff-cargo, CARGO_TARGET_DIR to ../rc-102-target, and the absolute manifest path; invoking Cargo from the checkout picks up the old parent vendor. ../rc-102-handoff-package.ps1 packages only after release success. Use an isolated Windows Sandbox for both locales at 100/150/200% DPI, clean install, cancel, 1.0.1→1.0.2 with populated local profile, and uninstall. Compare SQLite logically, including history, and settings. Then run the owned playback/Range/ETL matrix. Overall NOT READY.

- Interactive handoff: in the disposable Sandbox open the verified NSIS, choose Russian then English in separate runs, inspect welcome/shortcuts/folder at the current guest scale, cancel before Install and verify no new app registration. Then complete one interactive guest install and reopen setup to check the stored default language. Keep seek/audio/resume/close and privileged FileIO ETL open.

- Remaining interactive installer check: in disposable Sandbox select RU and EN separately, inspect Welcome, shortcuts and directory at current scale, cancel before Install and verify registry/files unchanged; complete one guest interactive install and reopen to verify the default language. Repeat visual checks at other DPI only in an authorized test VM. Windows playback seek/audio/resume/close is complete. Privileged FileIO remains open.

## Combined release acceptance

| Item | Evidence | Status |
| --- | --- | --- |
| Windows NSIS x64 | Installer source `716b151`, app `11a8129`; SHA-256 `cb51992eb0eaef06f709944e04a5bb4d548a291f114ea151c6f8023da33f816f` | Built and verified |
| Windows runtime | 105 Rust and seven JS suites, 1.77 GiB dual Range peak 1441.5 MiB, owned ArtPlayer seek/audio/resume and normal exit | Passed |
| Windows profile | Sandbox upgrade and uninstall preserved populated synthetic profile; Russian clean install observed on previous UTF-8 installer | Passed on those packages |
| Windows interactive installer | Verified full-width Components and pre-install cancel in Sandbox | RU/EN and cancel passed at observed 2032×1142; other DPI not tested |
| System-drive media file I/O | WPR returned `0x80070005`; no full FileIO trace for this build | Pending |
| Linux Flatpak x86_64 | QA source `a282a3f`; SHA-256 `9c26698a6ef66a08cebcd9fc38e67cdaadfcf16ce710f6417cc7f0a684e8a1cf`; physical XWayland QA retained | Runtime gate open |
| Linux AppImage | Current WSL build from `b13afd5`, SHA-256 `ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99` | QA only; Xvfb launch passed; host runtime gate pending |

Recheck the signed Flathub ref and both patches when GNOME Platform 50 changes. Build final Linux artifacts against verified dependencies and confirm the local entry point in WSL. Native Wayland is deferred. Combined release remains NOT READY.

- Current AppImage from b13afd5 passed isolated Ubuntu WSL Xvfb startup. Keep the existing XWayland QA evidence; other installer DPI and Windows FileIO remain open.

## Release dry-run manifest

| Asset | Local evidence | Publication decision |
| --- | --- | --- |
| `Pirate-Cinema-Setup-1.0.2-win-x64.exe` | `../rc-102-components-artifacts/{SHA256SUMS,BUILD_INFO.txt}`. Installer `716b151`, binary `11a8129`; SHA `cb51992eb0eaef06f709944e04a5bb4d548a291f114ea151c6f8023da33f816f` | Await remaining Windows gates and approval |
| `Pirate-Cinema-1.0.2-x86_64.AppImage` | `../rc-102-current-linux-artifacts/{SHA256SUMS,BUILD_INFO.txt}`. Source `b13afd5`; SHA `ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99` | QA only. Qualify against verified host GStreamer before promoting |
| `Pirate-Cinema-1.0.2-x86_64.flatpak` | `../../linux-handoff-9a7a3df/windows-handoff-9a7a3df/`. Source `a282a3f`; SHA `9c26698a6ef66a08cebcd9fc38e67cdaadfcf16ce710f6417cc7f0a684e8a1cf` | Exclude QA bundle; runtime gate open |

GitHub latest is v1.0.1 with the Windows setup, Linux AppImage, SHA256SUMS and third-party notices. The stable Download Center links match. The tagged workflow requires Windows, Linux, Flatpak and Arch smoke. Its publish step validates the exact asset set, SHA-256, source commit, the observed Flatpak runtime commit and checked-in acceptance evidence. The approval file is deliberately empty while the release gates are open.

For a joint release with Flatpak, wait for a supported signed runtime with both fixes and verify the resulting package. For Windows plus AppImage first, qualify the AppImage with a verified host codec stack, close the remaining Windows checks, then adjust the workflow to publish an explicit allowlist of NSIS, AppImage, SHA256SUMS and notices. Release Flatpak separately after its runtime gate closes. In either route regenerate SHA256SUMS from the exact selected files and confirm release assets before refreshing Download Center.

WPR is present but FileIO was denied. Tracerpt only consumes existing traces. No independently usable full recorder was found in the installed command paths checked. The scoped profile inventory does not close FileIO on C:. The observed 2032×1142 guest session does not establish DPI coverage.

- Use docs/CACHYOS_ACCEPTANCE.md for the single final AppImage session. To prepare reviewed approval, set GITHUB_SHA to the candidate commit and run python scripts/release_assets.py fingerprint packaging/flatpak/release-runtime.json. Record candidate_tree_sha256 only with matching evidence. Editing the approval file does not change this fingerprint; any other committed file change requires rechecking acceptance. CI receipts verify the actual uploaded bytes and source of that run.

### Windows checkpoint after physical KDE XWayland QA

The existing QA handoff at `../pirate-cinema-desktop-qa-handoff-04f3191` has the verified NSIS, AppImage and QA Flatpak, with `SHA256SUMS` and source provenance. The owner confirmed 432 seconds on KDE XWayland from Linux `ec6bb77`. See TEST_REPORT.md for scope. The pinned Windows FFmpeg match, full system-drive FileIO, alternate DPI and signed Flatpak runtime fix evidence remain open. No release approval was added. A Windows plus AppImage first release is an option if the owner approves that scope and the selected AppImage host dependencies and Windows checks are verified.

When Linux becomes available, copy `Pirate-Cinema-KDE-Audio.bundle` and its Linux-generated `sha256sum` to a new handoff folder on Z:. In Windows check the copied SHA-256 with `Get-FileHash`, then use `git bundle verify <bundle>` and `git bundle list-heads <bundle>`. Fetch the listed branch with `--no-tags` into a fresh `refs/qa/linux-kde-audio` ref. Verify that ref resolves to the intended full Linux commit beginning `8d42523`, then inspect ancestry and the audio diff before integrating. Keep the current Windows branch and packages intact until the review.

### Release scope decision after FFmpeg 9.1 QA

- Windows QA uses NSIS SHA-256 `4d38bc2399df142cd721525d3c21a86ecde919be7a4d2ef8c176ecb42931f7f6`. ArtPlayer acceptance is recorded. Keep the candidate in QA until the bundled FFmpeg corresponding sources and licenses are verified, or select an explicitly approved Windows package with user-provided FFmpeg. Full FileIO and alternate DPI remain separate.
- Linux AppImage source `b13afd5`, SHA-256 `ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99`, was rehashed from the preserved handoff. The local CachyOS record at `ec6bb77` lacks the host package versions and exact artifact hash, so no binding can be inferred. First use the existing Linux acceptance receipt if it has those fields. Only schedule another playback run if the original receipt cannot identify the artifact and installed codec stack.
- A Windows plus AppImage release requires an explicit scope decision and matching evidence for both packages. Flatpak stays in QA until the signed runtime carries both verified GStreamer fixes. Release approvals and public distribution were unchanged.

For alternate DPI, use the same QA installer hash in a fresh Windows Sandbox and change DPI only inside the guest, if supported. At a different measured scaling setting, open RU then EN Components and Install Location; verify all three components, directory and bottom controls fit. Cancel both runs before install and check that registration remains absent. This is separate from the existing 2032×1142 visual result and from the silent upgrade test.

### Next cross-platform acceptance

1. Transfer the Linux KDE audio bundle and its SHA-256 file. Follow the earlier verification and fresh-ref steps and review the exact 8d42523 ancestry and diff.
2. Build the AppImage from the resulting integrated tree. Record the new package SHA and app source. Use existing CachyOS evidence if it identifies that exact package and the installed signed codec stack; otherwise use the one fixture run in docs/CACHYOS_ACCEPTANCE.md after verifying both GStreamer fixes.
3. Keep Flatpak in QA until verified fixes are present in its signed runtime. The tested NVENC Windows package is preserved in ../ffmpeg-source-win64-qa. Alternate DPI requires a visible guest session. A complete C: FileIO check requires an authorized recorder; the existing WPR denial and scoped storage test remain documented.

- GNOME 51 and standalone Freedesktop 26.08 are still blocked as release candidates. The verified source chain presently pins GStreamer 1.28.6 without evidence of the two required backports. For Linux integration, fetch the exact Windows bundle into a fresh ref and compare ancestry with 8d42523 before integrating in a new worktree. Preserve both parent revisions and the existing QA package receipts.
