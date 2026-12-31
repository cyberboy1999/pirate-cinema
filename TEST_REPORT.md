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

## Repeat runs in the unlocked CachyOS session

Three alternating before/after runs used the same 600-card SQLite data, explicitly selected poster mode, the same native debug build settings, WebKitGTK 2.54.6, the XWayland backend and the same 1440×900 app window. The physical OS was CachyOS. The baseline displayed its first frame but then stopped reporting scroll events in every run. Baseline p95 during scrolling is therefore unavailable.

| Metric, median of three runs | Baseline | Optimized |
| --- | ---: | ---: |
| First WebView frames | 392.7 ms | 376.5 ms |
| Library preparation | 601.5 ms | 50.5 ms |
| Peak process-tree RSS | 2180.8 MiB | 550.4 MiB |
| Average app CPU over the run, % of one logical CPU | 93.5% | 5.5% |
| Scroll frame interval p95 | unavailable | 22 ms |
| Scroll UI timer delay p95 | unavailable | 16 ms |
| Events showing actual scroll | 0 in each run | 394–398 per run |

The earlier GUI timeouts included runs where KDE ScreenSaver reported a locked session and runs under competing builds. The controlled measurements above were repeated in the unlocked session without package compilation. They demonstrate the cached-poster workload and its fix. The historical pre-reset profile was unavailable, so its original cause remains unverified.

## 1.0.2 candidate packages

- **AppImage, real CachyOS Wayland:** the published-format bundle launched with the synthetic profile using extraction, and the same bundle's extracted AppRun launched on a clean profile with first frames in 685 ms. The candidate binary was built on Ubuntu 24.04 and its highest referenced GLIBC symbol version is 2.39. A read-only /tmp in one diagnostic run caused a GTK icon-loader abort; that was a test harness restriction and the clean rerun with private writable /tmp passed.
- **Flatpak, real CachyOS Wayland:** built from source inside GNOME SDK 50 with Cargo locked/offline and installed the local bundle. The standard manifest permits IPC/network, Wayland with fallback X11, PulseAudio and DRI. It does not grant filesystem or session-bus access. The clean profile rendered first frames, and the 600-card package run reached first frames in 705 ms. Its scroll p95 was 72 ms, above the controlled XWayland threshold, so package-wide scroll acceptance remains open. Overriding the network permission inside the Flatpak prevented the WebView from reaching first frames in these runs; the normal manifest launch passed.
- **Debian 12 userspace:** on the CachyOS kernel in a separate user namespace, the same installed Flatpak showed the `Pirate Cinema 1.0.2` window and emitted first WebView frames on Xvfb. The test environment's glibc was 2.36; the GNOME runtime's glibc was 2.42. This was an older userspace smoke test, not a physical Debian desktop or a portal test.
- **Flatpak persistence and file grants:** reinstalling the same bundle retained the SQLite file byte-for-byte. The existing migration unit test passed on a backup containing the catalog and settings, including a rejected second import. Atomic no-clobber rename succeeded inside the sandbox with an ephemeral Documents Portal grant for a file and separately for a directory. Full GUI import and a version-to-version upgrade are still separate verification items.
- **Flatpak playback, real CachyOS Wayland:** the owner launched an 18-second generated local fixture in the packaged app. The loopback tracker and peer served the complete 560,171-byte file. SQLite stored 18 seconds of played duration and Russian audio track 2. Seek position and graceful shutdown require confirmation from the owner or a timed diagnostic event.
- **Windows:** no Windows runtime was available for actual NSIS/WebView2 regression tests. No Windows candidate package is marked verified. No release, push or tag has been published.

Candidate SHA-256 digests:

```text
afd30ee7fd0618309e6db5a51db8dfd85dbcb9ecdfcab2bb12433328f4a26a10  Pirate-Cinema-1.0.2-x86_64.AppImage
5b47bf14c3e43048dd1c2ac158becf88d8dfccac3e1ed3e5ec54117396f61d6f  Pirate-Cinema-1.0.2-x86_64.flatpak
```

The AppImage was built at `faefec6`. The final Flatpak packaging commit is `e0df480`; its application executable is byte-for-byte identical to the already tested Flatpak executable from `05a33f2`. The final bundle includes the full notice files from the packaged C libraries and 1,040 Cargo notice files. The package output contains `BUILD_INFO.txt` with full source and runtime revisions and a checked `SHA256SUMS`.

## Candidate automated checks

- `cargo fmt -- --check` and `cargo clippy --locked --offline --all-targets --all-features -- -D warnings` passed on CachyOS.
- `cargo test --locked --offline` passed on 1.0.2 in an isolated network namespace with loopback: 83 library and 13 desktop tests passed, with 8 ignored.
- The opt-in 1568 MiB owned MP4 test ran two FX sessions, verified 206 ranges against source bytes, re-fetched evicted data, and released all reservations. Peak charged memory was exactly 1441 MiB. The test ran with disk mounts read-only and a private tmpfs.
- All seven JavaScript controller test files passed. The Python Download Center tests passed with the Flatpak package classification. Desktop metadata, AppStream validation, and release workflow YAML parsing passed.

## Graphics comparison and warm start

| Flatpak 600-card case | Wayland scroll frame p95 | XWayland scroll frame p95 |
| --- | ---: | ---: |
| Cached provider posters | 89 ms | 24 ms |
| Generated covers | 100 ms | 30 ms |

The graphics comparison used the normal Flatpak network permission and the same synthetic catalog with two cover settings. Retesting Wayland with the GPU stack unchanged gave 80 ms p95. Disabling DMA-BUF raised p95 to 809 ms, and the software-rendering run reached 222 ms. These are diagnostic samples on this GPU/runtime combination. Neither override is enabled by the bundle. DRI renderD128 was present inside the installed Flatpak.

The clean extracted AppImage's warm restart with copied XDG state reached first frames in 668 ms versus 685 ms with fresh state. The AppImage also opened the loopback fixture's card; playback acceptance in that package was not recorded. The compact Flatpak case recorded 18/18 seconds and selected audio language `rus`. The expanded migration test passed with a favorite and per-file progress in addition to the library and settings.

The timeout in earlier diagnostic wrappers did not reliably stop the Flatpak sandbox. Ten leftover test instances were identified by both their isolated installation and per-run environment and stopped. The harness now records the Flatpak instance ID, samples its inner process tree, and stops that individual instance on timeout. A separated rerun with the updated package recorded 72 ms p95 on Wayland and 23 ms on XWayland. Native Wayland AppImage measured 71 ms in the same 600-card poster configuration. The delays therefore reproduce across both package formats on Wayland. The compositor/rendering cause is still open.

The final license-complete Flatpak commit `51aa8d5a615ab2cbc5dd10b53374b7814a57105e9a3fbebd3829500087b1a876` was installed and launched again under Debian 12 userspace. A timeout regression verified that the monitor waits until the exact Flatpak instance disappears. The standalone graphics probe produced no usable frame measurements, so it did not establish a CSS-level rendering cause.

## Wayland poster experiment and in-place AppImage upgrade

The standalone WebKitGTK probe produced frame measurements after switching from a local-file navigation to explicit HTML loading. Its p95 was 23 ms for both the control and the solid header, and 19 ms with deferred poster rendering. The follow-up ran the actual native app under Wayland with the same 600-card profile, one binary and an alternating runtime toggle. Control p95 values were 75, 72 and 72 ms. Deferred poster rendering gave 75, 75 and 75 ms. The experimental CSS and its toggle were removed from the source tree. No fix for the Wayland frame pacing has been verified.

The extracted AppImage builds for 1.0.1 and 1.0.2 ran in sequence with the same isolated copy of the available profile and XDG directories. The SQLite data-only dumps matched byte-for-byte, and `PRAGMA integrity_check` returned `ok`. A further monitored launch of 1.0.2 emitted library-read and first-frame events using that profile. This exercises the cross-version AppImage profile path. The Flatpak cross-version follow-up is recorded below. The GUI-driven AppImage-to-Flatpak import remains pending.

## AppImage playback and normal window close

The unmodified 1.0.2 AppImage payload ran on CachyOS in a private Xvfb display and private network namespace. A loopback tracker and peer served the owned 18-second MP4. ArtPlayer displayed the video, a click on the seek bar changed its position, and SQLite recorded 6/18 seconds after the window closed. The app exited with status 0 after receiving `WM_DELETE_WINDOW`. This was a packaged playback test on a virtual X11 display. Physical Wayland performance and the AppImage audio-track change were outside this test.

## Current release decision

**NOT READY.** The Linux candidates retain their previously verified hashes. The 600-card Wayland case still exceeds the frame threshold. GUI profile transfer and Windows/NSIS regression are outstanding. Publication remains gated.

## Flatpak cross-version and playback follow-up

A local QA-only Flatpak was assembled from the 1.0.1 application source at `21635d0` using the current package recipe and the same app ID as the candidate. It was never a published 1.0.1 Flatpak. Both the QA package and the final 1.0.2 Flatpak opened in Debian 12 userspace with glibc 2.36 under a private Xvfb display. The launch used the same copied XDG profile across the reinstall. The SQLite data-only dumps matched and integrity check returned `ok`. The updated app emitted its first-frame event. The final candidate is active in the isolated QA installation again. See `flatpak-upgrade-fixture/verify/upgrade.log` in the workspace.

The final 1.0.2 Flatpak also played the 18-second owned loopback fixture in the same Debian 12 setup. The player was paused at 00:07, then the progress control moved the frame timestamp to 00:14.240. Normal window close returned status 0 and SQLite stored 14/18 seconds. The snapshots are in `runs/flatpak-debian12-seek-confirmed`. These checks use a virtual X11 display. The real CachyOS audio-selection evidence remains the separate compact Flatpak case.

## Additional Wayland isolation

Three paired native app runs compared repeated scroll-extent reads with caching the extent once during the benchmark. Control frame p95 was 70, 70 and 71 ms. The cached-extent result was 70, 71 and 71 ms. The timed JavaScript scroll callback had p95 1 ms in every run. The temporary diagnostics were removed. The measurements rule out the measured callback work as an explanation for the full frame interval.

Three paired Wayland runs of the packaged AppImage compared the system default with requesting `GDK_SCALE=1` for the process only. The system p95 was 71, 71 and 71 ms, and the override was 71, 70 and 71 ms. Both physical displays report scale 1.5 in the compositor. The process override did not improve the measurement. It does not by itself establish the effective GTK buffer scale or the renderer bottleneck.

## Portal and release checks

The private D-Bus session's real Documents Portal could not mount its own FUSE filesystem. The kernel reported `Operation not permitted`. No desktop settings were changed. The host portal grant checks and the staged import unit test still pass as separate evidence. The owner-facing chooser and restart need confirmation in a normal desktop session. A synthetic AppImage-format backup with the verified 6/18-second playback row and an isolated launch/verify helper are ready under `runs/gui-profile-transfer`. Only the separate target tree is granted to the Flatpak before opening the chooser.

Static CI validation covered the release job dependency graph, tag-only publication condition, Flatpak bundle upload glob and manifest identity. Desktop and AppStream validators passed. Both local candidate hashes match. The CI publication workflow was not dispatched.

## Native Wayland catalog size and toolkit controls

Three passes on CachyOS compared the release-format AppImage payload with a standalone GTK3 WebKitGTK 2.54.6 control in a 1440 × 900 logical window. Both ran on the same native Wayland session and GPU driver with fresh isolated XDG state, synthetic catalogs and the same scroll benchmark. The control rendered representative card markup and the same 30 PNGs. The 0-card case had no scrolling. The intermediate control run that overlapped the protocol trace was moved out of the accepted series and rerun independently.

| Cards and test surface | Frame interval p95, ms | UI timer delay p95, ms | WebKit CPU, % of one logical CPU |
| --- | ---: | ---: | ---: |
| 0, AppImage idle | 16 | 2 | 1.3 |
| 0, GTK control idle | 16 | 2 | 0.9 |
| 50, AppImage scrolling | 69 | 20 | 98.2 |
| 50, GTK control scrolling | 18 | 3 | 18.2 |
| 50, Dioxus/Wry control scrolling | 68 | 19 | 90.0 |
| 600, AppImage scrolling | 70 | 20 | 99.9 |
| 600, GTK control scrolling | 20 | 16 | 98.8 |

Values are medians of the three runs. AppImage frame p95 was 70/69/68 ms for 50 cards and 69/70/72 ms for 600. System-wide GPU medians varied across runs, including idle runs. These readings cannot attribute load to the application. The 600-card GTK control also used almost an entire CPU core in the WebKit process and continued to issue frames much faster than the AppImage.

The minimal Dioxus/Wry control used the GTK control's card markup, equivalent images via a scoped local asset handler and the existing diagnostics protocol. It reached 68 ms p95 on each of three 50-card runs. These results reproduce the symptom independently of the application's library preparation, database work and full UI. The probes differ in document loading, window setup and WebView embedding. The measurements do not identify which of those differences triggers the slower path.

A separate 50-card client protocol trace recorded 1440 × 900 toplevel configure events for both surfaces at advertised output modes near 300 Hz. AppImage top-level frame requests had median 63.8 ms and p95 68.4 ms between requests. The matching request-to-callback delay was 2.7 ms median and 4.1 ms p95. The standalone control emitted regular EGL-queue callbacks at about 16.7 ms during scrolling, with top-level default-queue frame requests confined to startup. The visible gap in the AppImage is between requests. The trace gives no indication that the compositor held those matched callbacks for the full frame interval. It does not isolate a particular WebKit, Wry, GTK or NVIDIA defect.

Raw timing, process and filtered protocol records are in `runs/wayland-size-matrix` in the Btrfs workspace. The app and package defaults remain unchanged. The documented per-launch XWayland option measured 22–23 ms p95 in prior CachyOS package tests. The native Wayland result exceeds the 35 ms acceptance threshold.

## Remaining manual checks

1. On the normal CachyOS desktop, run `runs/gui-profile-transfer/check-transfer.sh run` from the Btrfs workspace. Open **Settings → Maintenance → Import AppImage backup**, select the printed `backup` folder via the system chooser, then close the app normally.
2. Run the same command again. Confirm that Library shows **Owned QA fixture**, then close the app and run `runs/gui-profile-transfer/check-transfer.sh verify`. Expect SQLite integrity `ok`, the saved 6/18-second position and matching settings, with the original isolated target profile still empty.
3. On Windows, use an isolated test account or profile. Install the known Windows 1.0.1 package, create test settings, a library record and playback progress, then install the 1.0.2 NSIS candidate over it. Verify WebView2 startup, library/navigation/search, preserved settings and progress, owned-media playback/seek, audio selection if applicable, and normal close. Record installer version, Windows version, WebView2 version and results.

**NOT READY.** Native Wayland still misses the scrolling threshold. The normal desktop chooser import and Windows/NSIS checks remain open. No package rebuild was required for this documentation checkpoint.

## Wayland embedding and load-path controls

On the same CachyOS session with WebKitGTK 2.54.6, the 50-card embedding probe used one local page, one set of PNGs, a 1440 × 900 logical window and the same scrolling driver. The plain GTK and Wry probes used a GTK vertical box and delivered diagnostics via document title notifications. The Tao probe put that Wry WebView in Tao's default vertical box and ran Tao's waiting event loop. There were no package, dependency, sandbox or desktop configuration changes.

| 50-card variant | Scroll frame p95 by run, ms |
| --- | --- |
| GTK WebKit, inline HTML | 18 |
| GTK WebKit, local scheme navigation | 18 |
| Wry in GTK, inline HTML | 18 |
| Wry in GTK, local scheme navigation | 17 / 18 / 18 |
| Wry in Tao, local scheme navigation | 18 / 18 / 18 |
| Dioxus, eval reporting over Dioxus IPC | 68 / 70 / 68 |
| Dioxus, eval reporting over document title | 68 / 68 / 68 |
| Dioxus, statically parsed custom index and title reporting | 68 |

The original HTML and custom-scheme comparisons establish that Wry, Tao and custom-scheme document navigation can all draw this workload below the 35 ms gate on this machine. Dioxus remained slow after routing the measurement over document title notifications. The static index test also removed the diagnostic eval and the runtime card DOM insertion, while retaining the Dioxus bootstrap. It recorded 50 decoded images and a 1440 × 853 content viewport. The matched Tao/Wry probe served the same static HTML, inline CSS, diagnostic module and 50 images at `dioxus://index.html/` using the same resource paths. It recorded the same 1440 × 853 content viewport and 50 decoded images, with 18 ms frame p95 and 3 ms timer p95. The Dioxus static index recorded 68 ms and 19 ms on the same metrics. The remaining differences include the injected Dioxus bootstrap and its WebView configuration. A targeted upstream follow-up is to compare matched Wry with Dioxus-equivalent WebView settings, then add the interpreter and edit bridge together with their expected IPC handlers, keeping the static document and its measurement fixed. These checks do not assign fault to a specific upstream component.

The probe sources, launcher scripts and per-run results are under `runs/wayland-size-matrix/embed` in the Btrfs workspace. `probe.rs` tests plain GTK, Wry and Tao without the Dioxus runtime. `../dioxus-reporting.rs` and `../dioxus-index.rs` reproduce the slow Dioxus cases without the application. Each result directory contains timing JSONL, process metrics and the console log. The probes use synthetic posters and an isolated profile.

**NOT READY.** No safe application setting met the native Wayland criterion. The existing per-launch XWayland option remains available. The normal portal import and Windows checks remain manual.

## Native Wayland renderer selection

Source review found that Dioxus 0.7.10's default Linux fallback runs after Tao initializes GTK. In a Wayland session with DRI, it sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` and then writes `GDK_BACKEND=x11`. The latter write does not change the already-created GTK display. This explains how the application could be running on native Wayland while using the fallback renderer. The previously matched standalone Wry/Tao control did not run that Dioxus initialization.

In the minimal Dioxus custom index, a single configuration opt-out changed scroll frame p95 from 68 to 18 ms, with the same Dioxus interpreter, edit bridge and title measurement still running. This isolates the fallback setting with the real Dioxus bridge. An initial app variant scoped the opt-out to the Wayland session environment. That was too broad for an explicit XWayland launch in the same session. WebKitGTK reported GBM allocation errors and emitted no first-frame event in that XWayland trial. The trial is preserved and excluded from the final comparison.

Code checkpoint `10a3bf0` uses the actual GTK backend from Tao's existing Linux event loop. It opts out of the Dioxus fallback only when Tao has selected native Wayland and retains Dioxus behavior when Tao selects X11. No environment override, global setting, application data, WebKit sandbox setting or non-Linux behavior was changed by the application.

Three alternating pairs per case used locked offline desktop debug builds, fresh isolated XDG state, the same catalog, window dimensions and compositor settings, with WebKitGTK 2.54.6 on CachyOS. Each entry below is the median across the three runs. Peak RSS is summed across the process tree and can count shared pages more than once.

| Scenario | Scroll frame p95, ms | UI timer p95, ms | First frames, ms | Peak RSS, MiB |
| --- | ---: | ---: | ---: | ---: |
| Wayland 50, before | 69 | 20 | 606.5 | 710.5 |
| Wayland 50, fixed | 18 | 4 | 745.4 | 837.4 |
| Wayland 600, before | 71 | 24 | 616.2 | 723.2 |
| Wayland 600, fixed | 23 | 16 | 727.2 | 915.8 |
| XWayland 600, before | 22 | 16 | 391.2 | 551.1 |
| XWayland 600, fixed | 22 | 16 | 387.6 | 546.9 |

All fixed native runs met the 35 ms frame threshold. Raw fixed values were 18/18/18 ms at 50 cards and 22/24/23 ms at 600. Fixed XWayland was 23/22/22 ms versus 22/22/22 ms before. Native first frames took 111–139 ms longer and the summed RSS estimate increased by 127–193 MiB. Both measurements exceed the 10% reference margin on native Wayland. The two native resource deltas are open acceptance items. XWayland remained within its startup and RSS margins. The raw records and launch scripts are under `runs/wayland-size-matrix/embed/dma-config`.

**NOT READY.** The source-level scrolling gate now passes on the tested CachyOS stack. The resource margins, packaged verification of this change, the ordinary portal import and Windows/NSIS checks remain release items. Older package results in this report apply to the preserved pre-fix candidates.

## Rebuilt 1.0.2 packages

Both AppImage and Flatpak were rebuilt from `10a3bf0`. The AppImage references GLIBC 2.39. The Flatpak is OSTree commit `8137df38ce99c4218486433383f5338176e102895d78b402ce9629903217565d`. The new artifacts, checksums and build information are in `wayland-fixed-builds/candidate`. The old artifacts remain in `release-candidate`.

With 600 cards under native Wayland and GTK backend selection left to the session, the AppImage measured frame p95 23 ms and timer p95 16 ms. Flatpak frame p95 was 27, 27 and 28 ms, with timer p95 23 ms on all three runs. This meets the 35 ms frame threshold and leaves the Flatpak above the 20 ms timer target.

Both updated packages played the owned 18-second fixture under Xvfb, sought to about 14 seconds and saved 14/18 after normal window close. The upgraded Flatpak opened and rendered under Debian 12 userspace after installation over the QA-only 1.0.1 package. SQLite data-only dumps matched and integrity check passed. Locked offline formatting, strict Clippy and all 96 non-ignored Rust tests passed. Desktop and AppStream metadata validation passed. Prior FX-Torrent peak evidence remains 1441 MiB. No buffer code changed.

**Linux NOT READY.** The rebuilt packages pass the measured frame threshold. Linux still has open resource, Flatpak timer and ordinary chooser checks. Windows/NSIS also remains open for the overall release.

## Release-build resource comparison

Three fresh runs per package and version used the same 600-card profile, 1440 × 900 logical window and native Wayland backend on CachyOS. Runs were grouped by package revision. The comparison used the existing pre-fix release artifacts and the rebuilt release artifacts. Peak RSS and PSS aggregate the sampled process tree. PSS apportions shared pages and complements the existing RSS criterion.

| Package revision | Frame p95, ms | UI timer p95, ms | First frames, ms | Peak RSS, MiB | Peak PSS, MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| AppImage before | 70 | 24 | 582.3 | 712.8 | 460.2 |
| AppImage fixed | 24 | 17 | 650.7 | 895.4 | 589.3 |
| Flatpak before | 73 | 26 | 731.1 | 727.7 | 530.9 |
| Flatpak fixed | 28 | 23 | 804.5 | 791.4 | 546.3 |

The native first-frame medians increased by 68.4 ms (11.75%) for AppImage and by 73.4 ms (10.04%) for Flatpak. Both medians remained below one second and both exceeded the existing 10% relative margin. AppImage peak RSS increased 182.6 MiB (25.62%), and PSS increased 129.1 MiB. The WebKit web process alone grew from 260.0 to 348.2 MiB peak PSS. Flatpak peak RSS increased 63.7 MiB (8.75%) and PSS increased 15.4 MiB. AppImage library preparation stayed near 22–23 ms. The AppImage delay was measured after Rust startup and before the first WebView frames. The data do not establish which WebKit initialization step adds that time.

The measurements support a renderer resource trade-off on this stack. The PSS results distinguish shared-page accounting from the actual change in AppImage memory, while the timed runs cannot establish a leak. The Flatpak timer remains above the 20 ms target with 600 cards. No additional application-side optimization has demonstrated an improvement on these margins without sacrificing the measured scroll behavior.

The rebuilt AppImage also opened a copy of the historical 1.0.1 profile, emitted first frames after 593.6 ms and preserved the SQLite data-only dump byte-for-byte. Integrity check returned `ok`.

The release measurements and scratch sampler are in `wayland-fixed-builds/package-matrix`.

## Final Linux package matrix

Three scroll runs per cell used the rebuilt packages. Values are medians of the per-run p95. The frame limit is 35 ms and the UI timer target is 20 ms.

| Backend and catalog | AppImage frame / timer, ms | Flatpak frame / timer, ms |
| --- | ---: | ---: |
| Wayland, 50 cards | 18 / 3 | 18 / 4 |
| Wayland, 600 cards | 24 / 17 | 28 / 23 |
| XWayland, 50 cards | 20 / 18 | 21 / 17 |
| XWayland, 600 cards | 22 / 17 | 23 / 19 |

All 24 rebuilt-package frame measurements passed. One AppImage XWayland 50-card run recorded a UI timer p95 of 21 ms, with a median of 18 ms. The native Flatpak 600-card timer p95 measured 22–23 ms in the release comparison and 23 ms across the separate default-backend series.

**Linux NOT READY.** Frame pacing passes the tested gate. The native startup margins, AppImage peak RSS margin, Flatpak native 600-card timer and normal desktop chooser import remain open. The isolated chooser encountered a Documents Portal mount restriction. To verify the ordinary chooser, use the manual sequence above with the QA helper pinned to the rebuilt Flatpak commit. **Overall release NOT READY.** Windows/NSIS also requires an actual Windows run.

## Native resource phase isolation

The existing release packages were measured with fresh 0-, 50- and 600-card profiles on CachyOS. Each package/revision/catalog cell contains three runs. Existing 600-card release runs and fixed 50-card runs were reused. The new small and empty cases use the same monitor. First-frame values below use the browser event timestamp itself. The acceptance table above uses the recorded event arrival time, so differences of a few tenths of a millisecond are expected.

| Package and cards | First frame before → fixed, ms | Peak tree PSS before → fixed, MiB | Web-process peak PSS before → fixed, MiB |
| --- | ---: | ---: | ---: |
| AppImage 0 | 596.8 → 648.8 | 343.5 → 445.6 | 158.5 → 215.6 |
| AppImage 50 | 572.0 → 645.0 | 408.6 → 510.0 | 222.9 → 278.7 |
| AppImage 600 | 582.1 → 650.6 | 460.2 → 589.3 | 260.0 → 348.2 |
| Flatpak 0 | 711.3 → 766.4 | 416.6 → 430.1 | 160.0 → 207.4 |
| Flatpak 50 | 711.9 → 760.6 | 494.8 → 477.6 | 242.9 → 254.4 |
| Flatpak 600 | 731.0 → 804.3 | 530.9 → 546.3 | 248.3 → 310.8 |

In AppImage, about 102 MiB of the 129 MiB 600-card tree PSS increase was already present with zero cards. The first-frame delay was already 52 ms with zero cards. The AppImage launcher reached Rust in 35–38 ms across cases. At 600 cards the Rust-start-to-frame median was 545.9 → 614.4 ms, while library preparation was 22.7 → 22.4 ms. This places the observed startup increase after Rust entry and outside the measured catalog preparation. At 600 cards, Flatpak showed 647.2 → 717.9 ms from Rust entry to the first frames and 22.9 → 24.3 ms of catalog preparation. Flatpak uses runtime WebKitGTK 2.54.4. AppImage uses CachyOS host WebKitGTK 2.54.6. Renderer integration and the runtime environment differ, so this is not a controlled comparison of WebKit versions.

A standalone GTK3 WebKitGTK control on the same host used the same window and representative page and changed only the process-local renderer override. These are exploratory single before/after runs. With zero images, first frame was 391.2 → 538.5 ms and peak tree PSS 267.0 → 394.5 MiB. With 50 cards the peak was 342.1 → 469.1 MiB. Both 50-card cases produced 30 completed PNG resource records and reached 50 available image elements. The first PNG resource completion was 479.9 → 524.2 ms from launch, while first frame was 588.9 → 580.1 ms in that pair. Resource completion and natural dimensions do not time the decoder or identify resident textures. The sampled DRM file descriptors exposed no per-client resident-memory fields. The control demonstrates a similar memory cost without Pirate Cinema or Dioxus. It does not show that the cost applies to every GPU or every WebKitGTK build.

The residual catalog-associated increase at 600 cards cannot be attributed to individual posters or textures with these counters. No scoped app-side resource change is supported by these measurements. The published acceptance targets remain 10% for startup and peak RSS and 20 ms for the UI timer. Code and package hashes remain at the already tested candidate. Raw reports are in `wayland-fixed-builds/package-matrix` and `engine-control`.

**Linux NOT READY; overall release NOT READY.** An owner decision is needed on whether to accept a documented exception for this Linux candidate while keeping the reference thresholds. On the 600-card native tests, AppImage first frame increased 582.3 → 650.7 ms (+11.75%) and peak RSS 712.8 → 895.4 MiB (+25.62%). Flatpak first frame increased 731.1 → 804.5 ms (+10.04%) and UI timer p95 was 23 ms. The ordinary desktop chooser import remains a separate manual Linux gate. Windows/NSIS remains a separate overall release gate.

## Owner-approved exception for the tested CachyOS candidate

On 28 December 2026 at 08:06 Yekaterinburg time, owner Stanislav chose to accept the measured trade-off and finish verification. This exception applies only to Pirate Cinema Desktop 1.0.2 built from `10a3bf0` and tested on CachyOS, with Flatpak OSTree commit `8137df38ce99c4218486433383f5338176e102895d78b402ce9629903217565d`. The accepted deviations are AppImage startup 582.3 → 650.7 ms (+11.75%) and peak RSS 712.8 → 895.4 MiB (+25.62%), Flatpak startup 731.1 → 804.5 ms (+10.04%), and Flatpak UI timer p95 23 ms with 600 cards. The 10% startup and peak RSS limits and the 20 ms UI timer target remain the reference criteria. The measured deviations are covered by the exception.

Both rebuilt SHA-256 digests, BUILD_INFO provenance, and the OSTree commit in the isolated QA installation were checked. The existing `runs/gui-profile-transfer/check-transfer.sh` is executable, pins the installed candidate, and points to the separate QA profile and backup. The backup SQLite integrity check passed, the library contains **Owned QA fixture**, and the playback row is 6/18 seconds. The target has no imported profile. The normal system dialog requires the operator to select the printed backup folder. The existing manual sequence above remains the verification procedure.

**Linux NOT READY** pending the ordinary chooser import, restart and helper verification. **Overall release NOT READY** also pending the Windows/NSIS run. The exception authorizes the measured deviations for this candidate only.

## Manual import launcher correction

The owner's two launch attempts did not write the isolated QA target. A read-only sandbox probe confirmed that the previous launcher supplied XDG overrides on the Flatpak command line, but the child shell received Flatpak's default per-app XDG paths. The original silent verification stopped on the missing QA database. Whether the earlier attempts imported into the default app profile is unverified. No files in that profile were inspected, edited, or removed.

The existing helper now exports the three QA XDG paths from inside the sandbox before executing the application. A sandbox preflight confirmed the expected path and write access to the QA directories without writing test data or launching the app. Verification now reports missing profile databases explicitly. The ordinary chooser and restart sequence must be completed with this corrected helper. **Linux NOT READY; overall release NOT READY.**

## Normal desktop import accepted

On 28 December 2026 the owner completed the normal chooser sequence with the corrected isolated QA launcher. The helper succeeded after the restart. A separate read-only verification found **Owned QA fixture** in the imported catalog, SQLite integrity `ok`, and the saved playback row at 6/18 seconds. The imported profile also contained its runtime cache directory after launch. The original QA profile had no playback rows. The settings files differ in JSON serialization, and their parsed values are identical. The helper now compares the serialized files quietly before checking parsed equality.

**Linux READY for the tested CachyOS 1.0.2 candidate.** The owner-approved resource and timer exception applies to this candidate. **Overall release NOT READY** pending the actual Windows/NSIS regression. No publication was performed.

## Windows integration checkpoint

Created codex/desktop-1.0.2-windows from the exported c13ed91 bundle. Carried over the two local RuTor changes from the 21635d0 worktree: release the search UI before background metadata and buffer compressed index reads. Both are shared code and require a Linux regression run for unified artifacts. Seven JS controller files passed. Windows Rust build and packaged acceptance are pending. Exported Linux artifacts retain their verified 10a3bf0 provenance. Overall NOT READY.

- Windows host reports Ryzen 7 5700X and GeForce RTX 4060. Free disk at preflight was 287.85 GiB on C: and 489.23 GiB on Z:. No performance sample has been accepted yet.

- Ubuntu WSL2 / WSLg 1.0.79: SHA-256 verified for both exported 10a3bf0 packages. AppImage initialized a native Wayland window, submitted buffers and received frame callbacks. XWayland exposed the visible title Pirate Cinema 1.0.2. Native Wayland log reports EGL/DRI render-device warnings. Flatpak runtime, playback, and rebuilt shared RuTor changes are outside this startup result. Logs in profile/wslg-102.

- Windows integration: cargo test --locked --offline passed 81 library + 12 GUI-binary tests, 8 ignored. Included the parallel two-session RAM-ledger and Range cases. The separate owned 1.77 GiB test is running; results go to ../rc-102-range.log. No claim of live GUI, exact 1536 MiB end-to-end usage or system-drive write tracing yet.

- Windows release and fmt/Clippy succeeded. Large owned Range test passed in 345.10 s (1,897,447,198 bytes, eviction/refetch, 756,023,296 peak charged bytes in one session). NSIS built and SHA-256 independently matched 3cf4c408a5f1e0f835e4590207dbb48b76ee5a0a63ebba24accb483fed903d68. Windows Sandbox opened but exposed no accessibility state and wrote no guest transcript. Upgrade, profile retention, GUI playback and performance remain unverified.

- Download Center: 17 Python tests passed, including published checksum links, missing packages and actual 1.0.2 candidate package names. Offline generation verified. WSL build has no final result yet. Sandbox output remains empty and no relevant host event log was found. Did not retry while desktop access was unavailable.

- Ubuntu WSL: 96 tests passed, 8 ignored; RuTor compression/parser test passed. Locked Clippy completed with nine warnings in vendored FX-Torrent. Release build 7m42s; ELF requests at most GLIBC_2.39. Linux AppImage SHA-256 58aee3739a18841682a5355a7f6b408aeb48ac3c1ef2ff79b6ced211c5c95488 (source 62622a2, ../rc-102-linux-artifacts). Xvfb exposed Pirate Cinema 1.0.2; timeout ended the smoke. DRI warnings remain and acceleration/normal close were not validated. Owned FFmpeg preflight passed on Windows and Ubuntu with explicit fixture paths.
- Windows two-session Range: 181.79s elapsed, peak ledger 1,511,522,304 bytes (1441.5 MiB), below 1536 MiB, eviction refetch and release assertions passed. ../rc-102-range-two.log. This does not measure FFmpeg/WebView RSS or verify writes on C: during live playback.

- Current AppImage SHA-256 independently matched 58aee3739a18841682a5355a7f6b408aeb48ac3c1ef2ff79b6ced211c5c95488. WSLg native Wayland set the application title, attached buffers and got surface-frame callbacks; XWayland showed the expected window title. Both held until the 18-second harness deadline. DRI render-device warnings persist. No graceful close or acceleration claim. Logs: ../rc-102-linux-wslg.log and ../rc-102-wslg/. Xvfb WebKit harness saw OPENED FIXTURE from real UI and exit 124 before START; seek, audio, resume and restart unverified. Log: ../rc-102-linux-playback-interop.log.

- Ubuntu WSL, integrated core from the existing 62622a2 build: with the same locally seeded 560,171-byte MP4, CLI returned a VOD HLS manifest (HTTP 200, six segments), first MPEG-TS segment (HTTP 200, 544,636 bytes), and Range HTTP 206 (4096 bytes matched the original). FFmpeg identified H.264 and both AAC tracks. Separate WebKitGTK/Xvfb capability probe reported MSE, HLS.js, H.264 and AAC supported despite DRI permission warnings. These probes do not reproduce the AppImage ArtPlayer timeout. No live retry performed because the cause is not yet isolated. Logs ../rc-102-hls-confirmed.log and ../rc-102-webkit-capabilities.log.

- Instrumented Xvfb AppImage run: first connection refused through WSL localhost forwarding before any input. A bounded readiness retry attached WebKit Network/Console successfully. The synthetic profile showed one catalog entry and fixture card; immediately after card click the detail did not expose a matching Play target to the harness. No post-Play HLS/media trace was established (no /watch/ request in the trace). The result is a UI harness blocker, not evidence of an HLS or GPU defect. Local evidence ../rc-102-inspector-forwarded.log and ../rc-102-inspector-run.log.

## Combined source Flatpak smoke

Commit a26d1c8 built offline for Cargo inside GNOME SDK 50. The resulting OSTree is 560e82e6d5ffddcf735dc3886606a53b26ddd0cf9fcaedac44cc38113516a526. In one 600-card smoke per backend, first frames were 1756.5/525.9 ms, frame p95 29/25 ms and UI timer p95 24/23 ms on Wayland/XWayland, respectively. Both SQLite integrity checks passed. These are single smoke samples. The previous performance exception was scoped to the prior candidate. The new supervised test and playback telemetry remain pending. See the separate build directory `flatpak-a26d1c8`.

## Linux torrent player fullscreen follow-up

The tester reported playback working with VPN off and the player failing to enter fullscreen. Commit fd61ace routes the Linux ArtPlayer fullscreen button through its web-fullscreen state and the existing desktop window bridge. Controller coverage verifies both transitions. Formatting, all JavaScript suites and 96 Rust tests passed. A separate GNOME 50 Flatpak was built and its checksum verified. Actual fullscreen entry, Escape and exit on the tester's compositor remain pending. The active QA installation was left in place for the ongoing session.

## CachyOS playback defect investigation

The owner session `session.pIJRwLRb` ran for 26 min 59 s before a normal exit. The diagnostic restart timed out after its configured interval. Both working copies passed SQLite integrity checks. The first run's WebView scroll p95 was 17 ms. These are WebView frame intervals and do not measure video presentation. The owner observed smooth initial playback followed by persistent stutter after seeking backward, including on the owned fixture. Pausing, reopening the player, and returning to the start after the trigger did not reliably clear it. The owner also observed that playback worked without VPN and reported a timeout with VPN. The pre-instrumentation log cannot attribute the timeout to a specific request, VPN component, or peer.

Using the 72-second loop of the owned QA clip under Xvfb, an actual backward seek from about 30 to 9.56 seconds completed with zero reported dropped video frames in the following samples, and the window closed normally. On native Wayland the automated seek went from 30.08 to 10.08 seconds in roughly 11 ms, with a continuous buffer and no reported drops. FFmpeg subprocess samples appeared during initial preparation (1.5–11 seconds) and not at the buffered native seek. A warm restart loaded the saved position at 34 seconds, sought to 14 seconds outside the initially buffered range, and started presenting video after about 0.86 seconds with zero reported dropped frames in the inspected samples. The persistent stutter did not reproduce in these controlled runs. Browser drop counters cannot rule out every compositor presentation issue.

The player now logs seek, buffer, readiness and video frame counters when the local QA event file is enabled. The native fullscreen fix uses the ArtPlayer web fullscreen state to request compositor fullscreen. Wayland tracing recorded entry, a 1707 × 960 configuration, exit, and restoration to 1440 × 900. This was an automated state transition test. The FX-Torrent timeout message now distinguishes metadata acquisition from playback preparation. The synthetic timeout test confirmed the message; no VPN behavior was changed.

A GTK header probe on CachyOS measured 47 logical pixels on native Wayland at GTK scale 2. Reducing vertical padding measured 39 logical pixels while the native controls stayed 34 × 30. XWayland used the window manager's 42-pixel external frame in the probe. The app applies the compact style only to its existing native Wayland GTK header and keeps its native controls. The regression results below apply to the unified package.

### Unified QA package result

The earlier padding-only change had no effect inside GNOME Platform 50 because its native title buttons had larger vertical margins. Matching GTK probes in that runtime measured 48 logical pixels before and 40 after the scoped title-button rule. All three native controls remained present at 30 × 30 logical pixels. The installed unified package built from `e91cdfa` confirmed an actual 40-pixel titlebar allocation. Dragging, resizing and individual button clicks were not manually exercised. XWayland retained its window-manager frame and passed the 600-card smoke at 23 ms frame p95. No desktop settings were changed.

The installed package repeated the Wayland backward seek from 30.08 to 10.08 seconds in about 15 ms. The video stayed buffered, and reported dropped frames remained zero for the next 19 seconds, including fullscreen and its exit. Wayland configured 1707 × 960 in fullscreen and restored 1440 × 900. The physical keyboard Escape was not separately exercised. The final package SHA-256 and installed OSTree were verified. All 97 non-ignored Rust tests and the JavaScript controller suites passed. The persistent stutter reported by the owner remains open because the controlled probes did not reproduce it. This is a QA candidate, not an accepted release.

## Physical frame-order report and isolated follow-up

The owner supplied a phone recording of the numbered owned fixture. The frame-by-frame review relayed to this workspace reports display order 359 → 345 → 361 around 8.28–8.37 s of the recording and 375 → 360 → 377 around 8.92–9.00 s. The embedded media times regress by 0.56–0.60 s. This is a presentation-order defect, independent of whether the browser reports dropped frames. The original phone upload was not available as a local file for independent pixel extraction in this workspace.

- Source and encoding: the 72-second fixture has 1,800 strictly increasing decoded video PTS. The fixture intentionally repeats the embedded counter at 18-second loop boundaries. The reported backwards frames precede that boundary. In independently encoded segments at 9, 12, 15, 18 and 21 seconds, both software x264 and Flatpak NVENC retained forward PTS and ordered source pixel matches. This verifies the sampled encoder output and does not prove what the physical display presented.
- Native Wayland app: after a scripted 20-second backwards seek, including fullscreen and return to windowed mode, the diagnostic browser callback yielded 1,219 confidently matched frame crops, one intended seek epoch, and zero unexpected PTS or pixel regressions. Pixel readback is upstream of the physical compositor and may change synchronization. This is not a reproduction of the phone symptom or evidence that it is fixed.
- X11 app in Xvfb: analysis of the actual 60 fps capture matched 791 of 1,920 screen samples with sufficient confidence. It found no unexpected reverse frame numbers among confident consecutive matches after excluding the seek. Unmatched samples and the physical NVIDIA display path are outside this result.
- Native Wayland with process-local DMA-BUF disabled reached playback and completed the seek. That run produced no successful canvas pixel batches, so it cannot establish a frame-order comparison or a mitigation.
- Positive control: injecting the reported sequence into the pixel analyser while keeping the diagnostic PTS increasing recovered both 359 → 345 and 375 → 360. This demonstrates that the detector can distinguish pixel regressions from timestamp regressions.
- Physical-output limit: the isolated nested KWin/Xvfb attempt failed to produce a usable composition capture. The first attempt exceeded the Unix socket path limit. With a short path, the nested compositor exited after GLX initialization warnings. The physical Wayland output has not been captured alongside app video telemetry. Use the normal compositor recording flow for a consented test-window capture if it becomes available.

The diagnostic artifact and detailed samples are under `frame-order-qa`. The tested QA package from `e91cdfa`, documented in `faaa5d4`, was preserved and restored in the isolated QA installation. No production renderer behavior was changed by the diagnostic commit. **NOT READY.** The visual regression is established by the phone evidence. Its cause and repair remain open.

The diagnostic source passes formatting, 97 non-ignored Rust tests and the JavaScript controller suites. Both the diagnostic and restored bundle SHA-256 files were verified.

## Warmed native and XWayland presentation follow-up

A separate Flatpak built from `e5afa3a` ran two 305-second tests with fresh copies of the previous isolated QA state and an extended local numbered fixture. The local fixture was the only active library entry for the probes. The real profile, VPN and desktop settings were untouched. Four timed 20-second backward seeks ran in each backend after initial playback. Runtime WebKitGTK was 2.54.4, GStreamer 1.26.11, and KWin 6.8.4.

The owner reported visible frame jumps at **2026-12-28 23:54:49 +05:00** during the live native Wayland test, before the first automatic seek. The logs were snapshotted while the window continued running. The batch ending 0.705 seconds after the report covers media 14.16–19.08 seconds and contains 123 sequential WebKit callbacks with confidently matched forward video pixels. The adjacent playback sample reports position 19.116 seconds, a continuous buffer and zero dropped frames. The observation is close to an intentional 18-second boundary in the looped fixture, so the exact image shown at the reported instant cannot be inferred. The earlier phone evidence shows regressions within a loop. The full native run captured 7,191 confidently matched WebKit frames, confirmed all four intentional seeks, and found no other backwards PTS or pixel matches in that capture path.

The physical desktop's real XWayland server hosted the second app window. FFmpeg captured that app window by its X11 window ID. It recorded 18,280 images, with 17,559 passing the automated match threshold. The five flagged reversals occurred during initial display. Inspecting their paired numbered pixel crops and timestamps showed forward frames, so these flags were false matches. No other unexpected reversal was flagged. The recording measures the XWayland window surface and cannot establish final native Wayland scanout order. SQLite integrity passed on both isolated test profiles.

KDE Spectacle exposes a window recording mode and the desktop ScreenCast portal is available. The necessary next boundary is a recording of only the native Wayland QA window, selected by the owner through the normal compositor picker, synchronized with the existing pixel/PTS log. A short protocol with exact commands and stop conditions is in `frame-order-soak/CAPTURE.ru.md`. A screenshot or zero browser drops is insufficient. The previous QA bundle was restored. The sustained diagnostic package and captured artifacts were kept separate. **NOT READY** pending identification and a verified repair of the physical presentation defect.

## Spectacle confirms stale frames in the native Wayland window

The owner selected the test window in the normal KDE recording flow and reported jumps from the beginning. `Screencast_20261229_002426.webm` is the identified test-window recording for `wayland.xjnhoCTZ`. The preserved copy is 2,905,393 bytes, VP9, 2160 × 1350, duration 7.361 seconds. It contains 216 encoded frames. It covers roughly media seconds 24–32 of the extended owned fixture and ends before the first programmed backwards seek, which began at 00:25:02.439 local time from media 60.114 s.

At recording PTS 0.411 → 0.428, visible source timecode **06.840 → 06.280** (fixture index 171 → 157) goes backwards. At 0.678 → 0.711, **07.120 → 06.560** (178 → 164) does the same. These are away from the fixture's 18-second loop reset. The pixel matcher found 27 high-margin near-0.6 s reversal candidates; individual crops verified the quoted examples. Relative to the recording clock, matched indices cluster near two offsets separated by 0.60 s. WebKit callback batches crossing the same interval for media 19.12–34.04 s contain continuously increasing media PTS and no reported drops. The visible indices and WebKit data are consistent with stale images appearing after the instrumented video-element boundary and by KWin's window capture. These counters do not identify the exact buffer owner or synchronization failure.

A process-local Wayland DMA-BUF-disabled comparator ran in the isolated QA profile and reached playback. The second Spectacle file available by timestamp could not be identified as the numbered test window, so it was excluded, and the renderer workaround is still unverified in a matched native capture. The existing XWayland window capture remains a passing comparison under the tested scenario. No global setting or default renderer was changed. The Spectacle pixels rule out a monitor-only explanation for this occurrence, and the phone recording independently shows a similar defect. **NOT READY** pending a verified renderer mitigation or root-cause repair.

## Matched KDE window recordings and the player clock

The owner supplied the recording directory. The two retained files show the isolated Pirate Cinema window playing the numbered owned fixture. The incorrectly selected window from 00:27 was excluded.

- Default native Wayland, session `wayland.2i66v0ie`, recording `Screencast_20261229_003200.webm`, 39.976 s. Among 739 consecutive pairs with a match margin of at least 7 on both frames, 121 moved backwards by 13–15 fixture frames. At recording time 0.126 → 0.159 s the matched indices are 54 → 40, a 0.56 s regression while the controls show 00:02 on both images. The first scripted seek began at 00:32:58 local time, after the recording ended. The separate user report of lag at 00:33:16 occurred after this capture ended.
- Native Wayland with DMA-BUF disabled for this process, session `wayland.lTUqCnzT`, recording `Screencast_20261229_002935.webm`, 52.682 s. Among 897 consecutive high-margin pairs there were zero 13–15 frame reversals. The single backwards pair at recording 41.281 s coincides with a logged seek at 00:30:17.381 local time. This comparator contains user seeks and differs in length from the default capture. It supports a process-local workaround for the measured stale-frame signature on this stack. Overall smoothness, long-duration behavior and the root cause remain open.
- The toolbar counts the full 07:12 item. The timecode burned into the QA pixels restarts approximately every 18 seconds by construction. A difference across a loop boundary is expected. The measured half-second backwards jump within a loop while the toolbar stays at 00:02 is a separate defect.

Both retained recordings, their hashes, per-frame matches and player telemetry are under `frame-order-soak`. No app code or default changed. **NOT READY** for native Wayland playback.

## Playback code review and next discriminating test

Reviewed renderer selection in 10a3bf0, the GTK-only header change in e91cdfa, the opt-in frame callback in df3725e, and the documentation changes in c13ed91, faaa5d4 and 56f5366. Existing Node controller, same-container switch and player-state tests passed. No application or package changes.

| Hypothesis | Code and evidence | One discriminating test if still needed |
| --- | --- | --- |
| App rerenders, reruns seek, or remounts the player | `dioxus.rs:505` watches playback selection. Existing player is reused for the same container and torrent at line 561. Line 788 saves position on seek; the native capture interval includes no post-start seek or waiting event. The regular backwards jump is visible before a user or scheduled seek. | Only if the standalone control passes, replay that case with source-attachment and player-generation markers to identify an unexpected mount. |
| HLS recovery or encoded frame order | `dioxus.rs:610` attaches a source, line 653 handles fatal HLS recovery, and line 640 restores startup position on metadata. Ordered encoded pixels and callback samples narrow this hypothesis. They leave room for an interaction between MSE and the presentation backend. | If direct MP4 passes, run the same standalone WebKitGTK view with the already verified HLS and bundled HLS.js, without ArtPlayer. |
| GTK/WebKit presentation with DMA-BUF | `dioxus.rs:212–219` constructs the Tao loop and determines its actual backend before Dioxus launch. Dioxus 0.7.10 `app.rs:111,613–630` sets the env flags only when its fallback is enabled. Current native Wayland skips that method's env writes, preserving an explicit Flatpak renderer override at process launch. KWin window capture shows the defect with the default and no corresponding half-second reversals in the short native override comparator. | First compare a plain GTK3 WebKitGTK 4.1 window with native HTML video, same numbered MP4, GNOME 50 runtime and render dimensions. Compare native Wayland and real XWayland once each using an authorized compositor window capture. Require zero unintended backwards numbered frames during uninterrupted playback and after one buffered backward seek. Browser readback alone cannot pass this check. |

Host WebKitGTK is 2.54.6 versus 2.54.4 in the tested Flatpak runtime. A host-only pass would be ambiguous. No new GUI loop was run during the review. The standalone presentation control requires a new correctly selected window capture; no unattended authorized capture source for native Wayland is available. The next comparison should pair both backends in the same runtime when capture is available. Status remains **NOT READY**.

### Standalone control prepared in the matched runtime

Built `frame-order-soak/standalone/player.c` with GNOME SDK 50 and compiled with warnings as errors. It uses GTK3 and ordinary HTML video in WebKitGTK, without Dioxus, ArtPlayer, MSE/HLS, FFmpeg or FX-Torrent. The fixture is the same `owned-long.mp4`. Its launcher gives each run its own WebKit storage. Startup smoke logs from the installed Flatpak runtime show WebKit 2.54.4, `GdkWaylandDisplay` and `GdkX11Display` respectively, and a `playing` event on both. The XWayland launcher matches the app fallback's process-local DMA-BUF setting. The default comparison closes automatically after 80 seconds and logs one planned 20-second rewind at media time 60 seconds. Smoke mode closes in eight seconds and verifies startup only.

The control has not yet been measured at the compositor output. Its video placement differs from the app window, so the existing Spectacle crop coordinates must be calibrated on this window before scoring. Use one authorized window recording on each backend, and exclude the scripted seek using the wall-clock events. A repeatable backwards jump in this control would reproduce the issue without the app player. A clean short control capture would narrow the next comparison to the MSE path or differences in surface geometry.

The transport review confirms Range validation and 206 response handling in `fx_stream.rs:806–838`, VOD segment numbering in `web_stream.rs:355–369`, and the shared 1536 MiB hard limit in `ram_budget.rs:9`. No transport edits were needed. The 00:33:16 lag report followed the default Wayland capture and its scripted seek in session `wayland.2i66v0ie`. The report timestamp is beyond the recording, and a frame-by-frame observation at that instant is unavailable.

The mounted NTFS path was absent during this checkpoint. The existing Btrfs worktree was used with 308 GiB available. Ponytail and systematic debugging guided the audit, with verification-before-completion applied to the control startup. Planning with Files is installed as a manual workflow without hooks. OpenUI is installed but its landing-page workflow does not cover this GTK test.

### Automated frame-order regression check

`tools/check_frame_order.py` checks adjacent confidently matched images from the existing pixel matcher. It distinguishes repeats, forward gaps, and the fixture's modulo-450 counter wrap from perceptible backwards candidates. Exclusions require explicit recording-clock seek windows. A capture with insufficient confident adjacent pairs returns an inconclusive exit status. The checker assumes adjacent samples track less than half a fixture loop; it is intended for continuous short recordings of this numbered fixture. Ambiguous pixel matches and incomplete coverage still require review.

`python -m unittest discover -s tools -p test_check_frame_order.py` passed five cases. The saved default Wayland capture fails the gate with 121 candidates in 739 pairs. The saved process-local DMA-BUF-disabled capture passes this short comparison with 889 pairs and zero candidates after excluding the independently logged seek at recording time 41.281 s. This validates the detector and historical comparison. No fresh native compositor frames or release candidate were produced by this check.

### Standalone XWayland window capture

Captured only the standalone control's X11 window (ID 35651591, 1492 × 1009) via its XWayland window ID. WebKitGTK 2.54.4 played the direct numbered MP4 with process-local DMA-BUF disabled as in the application's XWayland mode. The recording started during playback, with visible fixture frame 306 (12.240 s), and captured 64.700 seconds. The 80-second control timer closed the window before the grab's 75-second limit, ending the grab with an X11 geometry message. The finalized file decodes to 3,882 frames.

The media event log records the planned backwards seek to 40.073 s at recording time 47.896 s and completion 54 ms later. With crop `324:126:26:80` and exclusion `47.6:48.2`, the checker compared **3,843** adjacent confident pairs and found **zero** backwards candidates. Logs, SHA256, window geometry, recording and per-frame matches are in `frame-order-soak/standalone/capture-x11.5AumNcWT`. This is a measurement of the actual XWayland window surface. Native Wayland still needs an authorized compositor capture of the same standalone control for the comparison. Linux remains **NOT READY**.

### Native Wayland explicit synchronization check

A single eight-second standalone run used `WAYLAND_DEBUG=client` only for the test process and the existing Flatpak runtime. The control reported `GdkWaylandDisplay`, WebKitGTK 2.54.4, and playback. The client allocated three DMA-BUFs. Of 241 commits on the test toplevel surface, 238 attached one of these DMA-BUFs, and each set exactly one acquire point and one release point before commit. The remaining three commits had no identified DMA-BUF. No Wayland protocol error was logged. The trace and SHA256 are in `frame-order-soak/standalone/protocol.Q8Tfd8fu`.

The absence of acquire points described in [WebKitGTK 280210](https://bugs.webkit.org/show_bug.cgi?id=280210) was not reproduced in the checked DMA-BUF commits. [WebKitGTK 324551](https://bugs.webkit.org/show_bug.cgi?id=324551) concerns a protocol error during a shared-memory transition. [Dioxus 3667](https://github.com/DioxusLabs/dioxus/issues/3667) concerns window decorations. Neither report establishes the cause of the recurring stale video images observed here. The trace verifies the submission protocol, without observing the contents or signal time of the buffers. The compositor capture remains the necessary discriminating check. No renderer override or package change was made.

## Native Wayland reproduces stale video without the application player

The owner selected **Pirate Cinema QA standalone** through Spectacle. The preserved window-only recording `frame-order-soak/standalone/native-owner-010224/window.webm` is 2160 × 1422, 63.492 s. It uses the direct numbered H.264 MP4 in WebKitGTK 2.54.4, with no Dioxus, Wry, ArtPlayer, MSE/HLS, FFmpeg or FX-Torrent in the playback path. The native Wayland test used the default DMA-BUF renderer. The player log records a single programmed seek to 40.214 s and its completion 35 ms later. The recording seek transition is excluded at 56.55–57.60 s.

After that exclusion, the checker compared 1,683 confidently matched adjacent pairs and found nine backwards candidates. Independent crops show frames **132 → 118 → 134** (visible fixture time **05.280 → 04.720 → 05.360**) around recording time 57.775–57.858 s, and **147 → 133** around 58.391–58.425 s. Both are after the programmed seek and within a fixture loop. The grep/OCR crops, player log, SHA256 and per-frame matches are preserved alongside the recording. The previous XWayland standalone comparison used process-local DMA-BUF disable and found zero reversals in 3,843 adjacent pairs, including footage after its programmed rewind.

The direct-file reproduction establishes that the defect can occur in the native Wayland WebKitGTK/display stack independently of the app playback implementation. The experiment does not distinguish WebKitGTK buffer contents, GStreamer internals, driver synchronization and KWin composition. XWayland with the per-process DMA-BUF fallback is the best supported mitigation to qualify. Keep native Wayland as the default until release-scope evidence supports a change. No application source or Flatpak was modified by this experiment. **Linux NOT READY; the next candidate should be an explicit, per-app XWayland mode with isolated acceptance checks.**

## Renderer-flag Flatpak from 8cc18e2

Built and verified `flatpak-renderer-8cc18e2/Pirate-Cinema-1.0.2-x86_64.flatpak` from source `8cc18e26880e68b55f73238edb8e00053cb67946` against GNOME Platform 50. Installed OSTree `b5d490666b366cfdd5691a6f15b2317464a44d16e97f79b6387d10089d28ec2d` matched the local build repo. Bundle SHA256 is `e05e52078d3da1cd9352b0b263d65c019e39ebb10199a1eadfb51be78d8c32ae`. Installation was scoped to the existing isolated Flatpak QA store. Previous bundles were preserved.

- `--xwayland` reached the real X11 window and passed `GDK_BACKEND=x11` and `WEBKIT_DISABLE_DMABUF_RENDERER=1` to both WebKit children. The owned fixture played and sought from 60.308 to 40.308 s. The actual XWayland window capture `x11.ZwB08hJD` has 5,692 samples, 4,963 confident matches. All six automated backwards flags were false matches upon inspecting the numbered crops, where frames advanced or repeated. SQLite integrity passed.
- `--wayland-no-dmabuf` reached an actual KWin Wayland toplevel. Both WebKit children inherited `GDK_BACKEND=wayland` and `WEBKIT_DISABLE_DMABUF_RENDERER=1`. Playback sought from 60.239 to 40.239 s and continued with zero dropped frames in sampled telemetry. SQLite integrity passed. This run `wayland.gxvzfbCd` has no authorized compositor recording, so native mitigation remains unqualified for actual output.
- Formatting, all seven JavaScript test scripts, the five frame-order checker tests, and 103 non-ignored Rust tests passed. The first sandboxed Rust attempt could not bind loopback. The subsequent loopback-capable run passed all six affected tests. The default CLI test confirms no override flags are set without an explicit mode.

The XWayland evidence supports this opt-in compatibility mode for further acceptance. The native Wayland defect remains reproducible with the default graphics path. Duration, fullscreen/Escape, resume, interface performance and the hour-long owner acceptance for the new candidate remain open. **Linux NOT READY.** Windows verification remains separate.

## RuTor search and library add responsiveness

The desktop now publishes the direct source results before looking up external film metadata. The same movie/series lookup supplies the poster and any alternate title searches, with the original year filter, hash deduplication and search-generation guard still in force. Adding a release acknowledges new and already saved items in a separate status notice. Optional library enrichment runs after acknowledgment and no longer holds the add action busy. Backend errors still use the existing error notice.

The alias regression test passed. The updated ignored RuTor integration test passed in 3.51 s in an isolated namespace with loopback only. It exercised the direct search entry point on the compressed test index, local torrent add, duplicate and invalid magnets, SQLite and video-file enumeration. The 19 available desktop binary tests passed. This does not constitute a live RuTor or GUI acceptance test.

## Updated Flatpak and hour-long acceptance checkpoint

The separate bundle in `flatpak-rutor-8bd2486` was built from `8bd2486202d57e308f5bf85443b950d277e72075`, GNOME Platform 50. Its SHA256 is `b5a5bb4c881626300ca21e9e354e8837606ee2ddb503b5f20af02e609d248eba`; installed OSTree `9f84723cc0dbc0be8e779234df7087344d06d608f8390adb9ae95eb86ec49a3d` matched BUILD_INFO in the QA installation. Both previous bundles were retained. Desktop and AppStream metadata validation passed. Formatting, clippy with existing FX-Torrent dependency warnings, all seven JS scripts and 104 non-ignored Rust tests passed. The separate explicit loopback RuTor integration passed.

Packaged GUI test `gui-rutor.RxcuAiqY` used an authenticated Xvfb display, an isolated profile, local compressed index and loopback-only network. It found one fixture, displayed the successful add notice, displayed the duplicate notice on re-add, and retained one valid SQLite library row. This run preloaded the fixture's torrent metadata. The separate Rust integration validated fresh metadata exchange. No live tracker or protected media was accessed.

The final bundle also started the 3900-second, two-audio-track owned fixture via XWayland. Session `x11.cxrjQ24g` logged playback and continued to 13.639 s during the shortened diagnostic. The real XWayland recording yielded 2,271 samples and 932 confident matches. All five flagged backwards candidates were disproved from their numbered pixel crops. The first manual-mode launch `x11.DMSmsqIk` reached the fixture card and waited for the user's Watch action. The prepared `ACCEPTANCE.ru.md` and `acceptance.sh` explain this step, identify the opt-in XWayland mode, and provide 65 minutes of runtime and a separate diagnostics directory. The long fixture SHA256 is recorded independently. The 60-minute owner run has not yet been performed. **Linux NOT READY; the new package is ready for that acceptance run.** Windows/NSIS acceptance remains separate.

## Owner XWayland acceptance, shortened by owner

The owner closed session `x11.To4vCCPA` and accepted the shortened exercise. Launch 08:05:07.308, normal exit 08:09:57.857 local, 290.55 s total. First playback was logged at 08:06:02.841. The Watch click timestamp is unavailable, so launch-to-playing is not a measurement of player startup latency. The owner reported normal forward/backward seeks and fullscreen switching, with slow player startup still noticeable. Logged seeks took about 2.65 and 2.14 seconds, and a later playback start resumed near media second 784. There was one dropped frame in the seek interval, and SQLite integrity passed. This was not a 60-minute stability measurement. The owner considers the manual exercise complete. Native Wayland frame regression and startup latency remain open. Linux release readiness remains NOT READY.

LAN remote queue and writes were bounded in source. Five local tests passed. No refresh of the accepted QA Flatpak was built for these changes.

HLS session identifiers and Torznab direct-download policy hardened in source. Six focused tests passed. Packaged playback and the remaining WebView/IPC and dependency review are open.

## Security-hardening Flatpak checkpoint

Built source 86c5a76 into a separate GNOME Platform 50 bundle. SHA256: c2e9ce811d41e26ff31fdc8d640a6f2bafe7fa3f390885f3d97d2587af247477. Verified installed OSTree: e9ffc9d5c2eb4f8e52719c3d5036ea1dd34019895e10be9a8197b508237c5f41. The 34-second isolated XWayland smoke opened the owned fixture, reached playback, and passed SQLite integrity in x11.Aw3ppAi9. Neither app.log nor events.jsonl contained an HLS capability URL in that short run. External navigation, decoder failures, actual rendered frame order, the complete advisory scan and Windows acceptance were outside this test. Linux remains NOT READY for release.

Dependency update: offline Desktop cargo check passed. Seven Torznab tests, nine history tests and one Linux profile test passed. The new dependency revisions are source-only until the next Flatpak build.

## Dependency-refresh QA bundle

Flatpak facc1e1 SHA256: bb8cfb062ff548f0d9324820480924b5c10bee02c812ef2414053ed4c3b77594. Installed OSTree: 9c9c2b02c665e62e18310f851f645bcca94e528e80952aa4395588715016d222. All 108 non-ignored Rust tests and seven JS suites passed. Packaged Xvfb test gui-rutor.joxTbnDF found one local release and confirmed both add notices and one SQLite row. XWayland session x11.5ULIGion reached playback with the owned fixture and passed SQLite integrity. This smoke did not measure long-duration stability or presentation frame ordering. Release remains NOT READY because runtime media advisories and native Wayland remain open.

## Watch-to-playing startup diagnosis

Added opt-in, URL-free Linux timestamps for the Watch callback, source opening, probe completion, HLS publication and the first fragment. The existing video playing event is the final timestamp. The instrumented native debug build passed cargo check/build and all seven JS suites. Measurements used an authenticated Xvfb display, host WebKitGTK/FFmpeg and loopback-only seed with the owned 65-minute MP4. This experiment is separate from the Flatpak acceptance.

| Mode | Watch to source opened | Source open to FFmpeg probe done | HLS ready to first fragment loaded | HLS fragment first-byte stat | Watch to playing |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clean profile | 0.264 s | 17.006 s | 1.653 s | 131 ms | 19.795 s |
| Restart of same profile and seed | 0.264 s | 17.006 s | 0.505 s | 142 ms | 18.624 s |
| Clean profile, test seed TCP_NODELAY | 0.070 s | 17.003 s | 1.447 s | 142 ms | 19.352 s |
| Restart, test seed TCP_NODELAY | 0.259 s | 17.004 s | 0.508 s | 142 ms | 18.616 s |

The FFmpeg probe was the dominant interval and did not improve with the seed's TCP_NODELAY option. The source MP4 has a 4,476,050-byte moov atom. A single direct disk FFmpeg invocation read its parameters in 2.186 s, compared with about 17 s through the prepared FX loopback stream. This identifies the probe-over-FX interval. It does not isolate a particular range, scheduler, or parser defect. Next use a direct loopback HTTP Range control with the same MP4 to separate the FX reader from FFmpeg HTTP probing, then review the actual range/timing sequence. Raw evidence is in `playback-startup.WNdvQfHg` and `playback-startup-nodelay.Tnob74vw`. No production behavior was changed.

## FX startup range comparison and bounded prefetch

The same 65-minute owned MP4 and identical FFmpeg probe args produced the same duration, video and EN/RU stream metadata via disk (0.078 s with cached input) and plain loopback HTTP Range (0.092 s). The HTTP server answered `bytes=0-` with 206 and first body write in 0.334 ms. Socket bytes written include buffered data and are not an exact FFmpeg consumption count.

A separate local proxy recorded only range and timing fields from the actual FX path. The baseline returned 206 for `bytes=0-`, first body after 1.878 s, and the 1–4 MiB milestones at 4.880, 8.876, 11.877 and 14.876 s. No additional HTTP seek request was observed during that probe. This isolates the delay to delivery through FX, independently of FFmpeg's generic HTTP transport. The 128 KiB fixture pieces gave the former eight-piece look-ahead a 1 MiB window.

Expanded the small-piece look-ahead toward 4 MiB with a 32-piece maximum. The established half-stream capacity check, 1536 MiB shared limit and range implementation remain in place. First body stayed around 1.88 s, while the 4 MiB milestone moved to 9.889 s. With the same instrumented native debug configuration, cold Watch-to-playing changed from 19.927 to 14.743 s, and probe wall time from 17.044 to 12.043 s. The warm restart reached playing in 13.954 s versus the prior non-proxied warm baseline of 18.624 s. The measured improvement is for this owned fixture and peer, with no measured claim for public swarms. Evidence is under `playback-range-control.P2IQiP7v`, `playback-fx-range-evidence.LoJCqnpp` and `playback-fx-prefetch.Me0Gnmj0`.

Ten FX Rust tests passed, including range continuation, eviction, small-budget parallel reads, restart and the new bounded window regression. Two opt-in tests were skipped. New playback resumed at about 3 s and reached buffered playing without changing FFmpeg's input parameters. The current Flatpak predates this source change. No new release or prolonged rendering qualification.

## KDE window geometry and startup Flatpak

On the same KDE session with output scale 1.5, the previous issued QA Flatpak's XWayland window and a plain GTK3 control both reported KWin frame extents (left/right/top/bottom) 0/0/42/0 and neither set GTK client frame extents. Both advertised move, resize, minimize, maximize, fullscreen and close. This establishes matching server decoration geometry, without measuring any invisible KWin resize margins. Native Wayland reported a GTK titlebar allocation of 40 logical pixels with buffer scale 2. The trace shows surface geometry inset 45 logical pixels and an input rectangle extending 10 logical pixels beyond the window on each edge. The inset includes area outside the window geometry. It is not a measurement of a painted border. Frame styling was left unchanged. Only a visual comparison of visible shadow and a manual resize/drag test remain if the owner still sees excess thickness. Evidence: qa-window-frame.akJPF2FS.

Built and verified the Flatpak from 4711c1e, SHA256 058971b79488c512a4368d6c974d07552c441a8dac39148debf8dbe1c60b0ce1, installed OSTree 3878bf278171d97adf412025f515aafbe2f8de9077f0d113c030fbcad9498327. In x11.5lnAto6p, the long owned fixture reached playing 15.377 s after Watch, including 12.084 s to FFmpeg probe completion. This is a package confirmation of the native diagnostic result, rather than a controlled build-to-build timing comparison. The actual FX endpoint returned correct HTTP 206 and exact bytes from offsets 0 and 4 MiB. The automated backward seek completed from about 60.141 to 40.147 s, and SQLite integrity passed. The fixture contains two AAC tracks (eng and rus); interactive switching was outside this package smoke. The full Rust suite passed 109 non-ignored tests, including the shared 1536 MiB hard-cap and parallel range/eviction checks. All seven JavaScript suites passed. No runtime peak at the hard limit was attempted. Native Wayland frame order and the GStreamer security release gate remain open. Linux remains NOT READY.

Linux LAN remote link can now be revoked explicitly. Six local tests passed; median HTTP command RTT was 21.07 ms both before and after. The current QA Flatpak predates this source-only change.

Both GitHub Actions workflows validated locally with immutable action refs and job-scoped write permissions. Seventeen download-center tests passed. No publishing workflow executed.

## Playback generation and preflight guard

Static review found two distinct issues. The preflight guard still matched torrent hashes against session URL prefixes after session IDs became opaque, so it could miss an already prepared stream. It now matches the internal source hash. Linux playback starts also used the same HLS preparation epoch until close, and completion could update the player after a newer request. Each new Linux preparation now invalidates older preparation work, and stale completion releases its own result without updating the newer UI state.

Six web_stream unit tests passed, including superseded epoch rejection before opening a source. The isolated preflight entry-point check on a real owned MP4 and local seeded torrent passed in 11.10 s. It prepared HLS, got the expected preflight refusal, released the stream, and confirmed the hash no longer matched. The first fresh-metadata fixture variant timed out and two Xvfb OCR attempts could not reliably operate the button. The passing check used the same backend entry point as the button and known local metadata. Its temporary harness diff and logs are retained outside the source tree. No physical GUI timing race was reproduced. Desktop offline check/build passed. The existing QA Flatpak predates this change.

## Consolidated QA Flatpak 40e4213

Built and verified a separate artifact from 40e4213 with SHA256 7ba27f4c3f1925b0a15240ca8001b601ce495cd1a69171ddd6351b6104d6607e and installed OSTree f679e488453818227f0f96d167fcc4cf26c061cb5a35f0775dbc1ad49402cee6. All 111 non-ignored Rust tests and seven JavaScript suites passed. In the 98-second isolated real XWayland run x11.rCq0P8jl, Watch-to-playing was 15.374 s. Both HTTP ranges returned 206 and exact bytes from the owned fixture, and buffered rewind completed from 60.182 to 40.215 s. SQLite integrity passed. Sampled process-group peak RSS was 936.4 MiB and accounted PSS 560.6 MiB over 97.51 s. Process-group PSS is not the FX buffer ledger. This is a short test, not a sustained memory or physical frame-order qualification.

An isolated packaged GUI run on authenticated Xvfb with loopback-only networking verified EN → RU, forward seek from about 49.85 to 70.02 s, and backward seek from 76.91 to 57.04 s. The existing remote endpoint accepted commands with its QR credential, advertised two audio tracks, and stopped listening after the revoke action removed the profile credential. Closing the player returned to the owned fixture detail page. The owned A/B backend exercise used two local seeders, rejected stale A after starting B, opened B and rejected an in-flight preparation after close. The temporary test passed in 11.24 s. The package and A/B checks used separate QA profiles. No actual LAN clients, Windows installer, native Wayland frame ordering or untrusted media were tested. **Linux NOT READY; runtime media security and native Wayland playback remain open.**

Linux AppImage backup manifest/settings reads now enforce the existing 1 MiB bound during reading. Two Linux profile tests passed. No QA Flatpak rebuild for this source-only stage.

### Shared desktop backup restore

The existing synthetic 1.0.1 Flatpak upgrade fixture preserved its SQLite rows (saved 1.0.1/1.0.2 dumps). Shared restore separately passed its valid-backup test, including history, settings and the online database. Its new oversized-document regression failed before the fix and passed afterward: valid JSON one byte over 1 MiB is rejected for either backup.json or settings.json, leaving existing history and settings intact and SQLite integrity OK. All 10 history tests passed. The limits apply before database replacement.

QA Flatpak source 8dce684, OSTree 8168a5ceeccc91ae7a5706cfb80f215f2ae2ab336cdb20b87607c85defef46ec, SHA256 1d83afbd91799728006732da5c5adaf7b5d578400db711c98f5572b5971e15a7. Full loopback-only Rust regression: 113 passed, 9 ignored; all seven JS test files and rustfmt passed. Installed into the separate QA Flatpak store, confirmed the installed commit and launched in isolated Xvfb. The copied upgrade fixture emitted first WebView frames, matched the saved 1.0.1 SQLite data dump and passed SQLite integrity_check. This run did not measure native presentation, physical XWayland scrolling or playback. The 50/600 clean vs. migrated comparison runner is syntax-checked and requires four matched synthetic profiles before use.

The catalog comparison fixtures contain only owned synthetic titles and identical settings. Each 50/600-card pair has a fresh catalog and a legacy-history variant seeded using the media schema at 21635d0 with synthetic 6/18-second positions. This models a carried-over history at startup and does not exercise the native chooser. The first 20-second XWayland run on the fresh 50-card catalog recorded Rust startup and WebKit processes, but no first-frame or scroll timing event. SQLite integrity was OK with all 50 rows. Sampled tree peaks were 420.4 MiB RSS and 289.1 MiB available PSS before any instrumented scroll. The runner stopped at that failed prerequisite, so there is no matched p95 or memory comparison. Host xvfb-run is unavailable; the earlier isolated Debian Xvfb launch smoke still stands. Logs and fixtures are under flatpak-qa-8dce684.

Scroll harness follow-up on source 8dce684. In the actual KDE session, normalizing GDK/WebKit environment to the working QA launcher produced a visible 1440 × 900 XWayland window. The journal received Rust startup but no WebKit first-frame or batch event in 20 seconds. The collector already precreates its append-only journal, so the file requirement does not explain that run. It did explain an initial private control with no journal. With precreated journals in the private Debian Xvfb control, the same bundle and 50-card profile emitted first-frame and actual scroll events both with and without --xwayland, including with Flatpak --unshare=network. This narrows the failing condition to the live launch environment; it does not identify the exact mechanism or establish a real-session p95. No 600-card run or package rebuild. Evidence: flatpak-qa-8dce684/scroll-pair-mapped and xvfb-renderer.azAMYhQB.

### Private Xvfb profile comparison

Same QA Flatpak 8dce684, fixed 1600 × 1000 Xvfb screen, explicit X11 fallback and no external network. One run per row below, with a new PID namespace per run. Frame and timer percentiles use only batches with actual scroll events. RSS and PSS peaks cover the app and WebKit processes, sampled approximately twice per second.

| Profile | Scroll events | Frame p95 ms (n) | UI timer p95 ms | Peak RSS MiB | Peak PSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| clean-50 | 421 | 20.0 (505) | 19.0 | 446.4 | 320.1 |
| migrated-50 | 418 | 21.0 (503) | 15.0 | 445.4 | 318.9 |
| clean-600 | 374 | 23.0 (460) | 19.0 | 494.7 | 369.3 |
| migrated-600 | 384 | 22.0 (471) | 15.0 | 494.6 | 368.2 |

SQLite integrity, catalog counts, synthetic 6/18-second positions and settings passed in all four copies. The legacy-history fixture models carried-over data at startup. The first shared-PID run independently gave frame p95 20/20 ms and 22/22 ms; discard its memory comparison because earlier WebKit processes remained alive. Final logs: xvfb-profile-isolated.7YKyOCL2. This is diagnostic Xvfb evidence, with live KDE scroll and native video presentation still unresolved.

### Live XWayland blank-window localization

QA Flatpak 8dce684 on the real KDE session, 50 owned synthetic cards, separate profile and Flatpak network isolation. One XID-scoped capture of the newly created QA window showed a blank white client area. The window was focused on the current KDE workspace at 1440 × 900. The log contained Rust startup with no read_library, load_library_ui, first_frames or batch events. The window and console evidence place the symptom at UI startup/initial presentation and exclude a telemetry-only explanation for this run. Per-process WEBKIT_DISABLE_COMPOSITING_MODE=1 did not restore events. A private loopback inspector responded but advertised no targets; WebKit logged the portal explicitly rejecting inspector registration in the sandbox. That restriction is not evidence that the underlying WebView failed to create a page. The inspected Dioxus 0.7.10 source admits its first internal dioxus:// navigation independently of the app navigation callback. No product code or package change. Evidence directories: physical-window.3BtthY1O, x11-no-compositing, x11-inspector-control.

### Opt-in Linux startup markers

Diagnostic-only Flatpak cd1d81c, OSTree b76528ff166f155b9b2f50137d07bd274ac5bac49f4fd26ac0c9ef37e211af8f, SHA256 23e289a8a32e743d770c1ef5e2043fef519c3ee29a48bfca69447519ad9ebf53. The event verifier failed against the earlier Xvfb log (missing native_window_created) and passed against the new private Xvfb control. Format passed and targeted desktop binary suite passed 19 tests with 3 ignored. The markers use the existing opt-in journal and carry no URL, profile path, or credential payload.

Same candidate and synthetic 50-card snapshot with isolated Flatpak networking and explicit XWayland fallback. Private Xvfb emitted native_window_created, app_render_started, ui_eval_started, library read/load and first_frames in order. Physical KDE emitted native_window_created and app_render_started, then remained without ui_eval_started or library events through the 15-second window. Thus the Rust App render does begin. The evidence bounds the stall to initial render or startup task scheduling, before the diagnostic eval is submitted. The AppIndicator warning occurs just after App entry and synchronous tray construction is a candidate, but the control also warns, so that line does not identify a cause. Next bounded experiment is mark return from initial tray construction and App render, then consider a QA-only tray bypass if the first marker is missing. No functional workaround shipped.

### Initial tray and first App render return

Diagnostic source f562822, Flatpak OSTree 4789fe43edc28fc8e70aaf5cd2745fc33f47ca18365ce761033cdc9c93a9964c, SHA256 70ba873416180cd25893ecbe209f22ae58367b9e207abcc5d35a56aa4e201442. Formatter and targeted binary suite passed (19 passed, 3 ignored). The added marker verifier failed on the earlier journal and passed on this candidate's Xvfb control. Same clean synthetic 50-card snapshot, explicit XWayland fallback, isolated network in both runs. In KDE, synchronous tray setup returned in about 1.8 ms and the root App returned immediately afterward. Neither the diagnostic future nor the library timing appeared before cleanup. Xvfb completed tray setup in about 1.6 ms and proceeded to UI eval and first frame. Evidence: tray-boundary-qa/paired.FqLcm64A. Synchronous tray construction is ruled out for this reproduction; no tray behavior was changed.

### Dioxus loopback delivery boundary

No new build. Reused Flatpak f562822 with a copied 50-card fixture and isolated networking, comparing physical KDE XWayland to private Debian Xvfb. Sampled only counts of IPv4 loopback listener endpoints and established server-side sockets within the QA Flatpak network namespace; no payload, URL, port, or credentials retained. The first sampler attempt stopped before measurement because Flatpak writes the instance ID without a trailing newline; corrected before completing the pair. KDE recorded root render return and one listener with zero established server-side loopback connections in four samples approximately one second apart. Xvfb recorded first frames and two listeners with one established server-side loopback connection. At this stage the source identifies Dioxus as the initial listener; the later engine setup can add another. Socket counts alone cannot resolve transient connects or tell whether the WebSocket request was never issued, intercepted locally, or rejected.

In Dioxus 0.7.10 the initial page sends initialize before opening the edits WebSocket. The initialize handler rebuilds the Rust VDOM, then queues edits; poll_vdom waits for flush before polling component futures. This matches the returned Rust render and absent steady connection in the failing environment. Next bounded diagnostic: distinguish a failed browser connection attempt from local resolver/portal behavior inside the existing network isolation, collecting only sanitized outcomes. Evidence: edit-socket-qa/paired.GSbuxkI6.

### Isolated KDE startup restored with a QA-only resolver override

One matched KDE XWayland A/B on unchanged Flatpak f562822, identical own synthetic 50-card snapshots, and Flatpak network isolation in both runs. The only application launch difference was GIO_USE_PROXY_RESOLVER=dummy in the second run. Neither run inherited proxy/no_proxy variables. With the default resolver, initial App render returned but WebKit emitted no first-frame events and the namespace recorded zero TCP active and passive opens across samples. With the dummy resolver, the counters recorded one active and one passive open, with two established TCP endpoints (both sides of one local connection); WebKit showed its first frames at 487.5 ms, scroll frame p95 22.0 ms (434 samples), and timer p95 15.0 ms (144 samples). SQLite integrity was OK in both copies. A separate no-GUI, network-isolated GIO probe with a fixed localhost WebSocket URL confirmed that default lookup failed and the process-local dummy resolver returned a direct route. No external traffic or proxy addresses, route strings or credentials were collected.

This establishes that the resolver choice causes the blank-window symptom in this isolated KDE QA harness. It does not establish a defect in normal Flatpak network mode, the user's VPN, or native Wayland playback. The per-process override is optional in the isolated benchmark runner only. Product source, packages, VPN, host settings and sandbox permissions are unchanged. Evidence: proxy-loopback-qa/paired.nIstOv8i.

### Physical KDE XWayland profile comparison

Same f562822 QA package, four fresh isolated Flatpak instances, 1440 × 900 client geometry, 20 seconds each, and a process-local direct GIO resolver under Flatpak network isolation. One run per row. Frame and timer percentiles use only batches with actual scroll. Peaks include the app, WebKit Web and WebKit Network processes.

| Profile | Frames p95 ms (n) | UI timer p95 ms | Peak RSS MiB | Peak PSS MiB |
| --- | ---: | ---: | ---: | ---: |
| clean-50 | 21.0 (498) | 17.0 | 488.0 | 362.2 |
| migrated-50 | 21.0 (495) | 16.0 | 499.6 | 381.0 |
| clean-600 | 24.0 (450) | 21.0 | 535.8 | 410.0 |
| migrated-600 | 24.0 (449) | 21.0 | 540.0 | 413.2 |

Each copied profile passed SQLite integrity; engine library and history rows and original settings values remained equal. Flatpak instance IDs were distinct and cleanup was confirmed before the next start. PID namespace inode was reused by the kernel for the sequential runs. One metadata-only flatpak enter probe raced startup; later observations recovered window geometry and namespace metadata. No extra scroll pass was performed. At 600 cards UI timer p95 was 21 ms for both profiles, above the 20 ms reference. The 50-card peak PSS was 18.8 MiB higher with history in this single pair; this is a measured difference, not a confirmed repeatable regression. The data cover isolated KDE XWayland only.

### Consolidated QA candidate c9284e4

Flatpak OSTree 5f093f562d577bc6792cf73235c72d5ea19b8174ad1bb534cc0cf006006caffc, SHA256 8542904210fd8140e61e44561c97ae1ebdfe12bcc9b85242ca5acadfe762db8b. Built from c9284e4 with the same GNOME 50 runtime. rustfmt passed; locked offline Rust suite 114 passed, 9 ignored, zero failures. Seven JavaScript test files passed. The separate ignored RuTor synthetic integration initially stopped at its explicit QA guard; repeated with the required flag, empty profile and loopback-only namespace and passed. Torznab small/exact-limit/oversize validation ran in the Rust suite, not by opening the Settings dialog in the installed application.

| Profile | Frames p95 ms (n) | UI timer p95 ms | Peak RSS MiB | Peak PSS MiB |
| --- | ---: | ---: | ---: | ---: |
| clean-600 | 25.0 (448) | 23.0 | 534.7 | 408.7 |
| migrated-600 | 23.0 (453) | 19.0 | 539.6 | 412.8 |

600-card repeated pair, XWayland in physical KDE with QA-only resolver and Flatpak network isolation. Profiles matched original settings and catalog/history rows, integrity OK. Previous UI timer p95 was 21/21 ms. Repeat was 23/19 ms, so the exact value and direction did not repeat. Do not treat either profile as a consistent performance regression or declare that the timer reference is met across the pair.

The first owned playback run proved start and exit but the harness reacted to the initial seeked event. After correcting that condition, one isolated run on the 432-second dual-audio owned clip verified playing, a deliberate backward seek from 30.13 s to 10.20 s, ready state 4 afterward, normal window close with exit 0, and a persisted 13/432-second history row with SQLite integrity OK. The tracker and seed shared only the QA Flatpak loopback namespace. Audio switching and actual display frame order were not exercised in this package run.

Metadata response hardening is source-only after QA Flatpak c9284e4. The common bounded reader passed the local HTTP response tests without Content-Length (small, exactly 4 MiB, oversized by one byte, HTTP 503, and timeout) plus the existing catalog/metadata suite, 19 passed and 3 external cases ignored. Formatting and diff checks passed. The previously qualified Flatpak remains c9284e4 and does not include this change.

### Consolidated Linux 1.0.2 XWayland QA

Flatpak source a282a3f, OSTree 4381e4982189a2813d770acace47d9073634c623b5970d017f69c3b48e7133cd, SHA256 9c26698a6ef66a08cebcd9fc38e67cdaadfcf16ce710f6417cc7f0a684e8a1cf. Includes the Torznab and shared TVmaze/catalog response limits. Rustfmt and locked offline suite passed (115 Rust tests, 9 ignored, zero failures). All seven JavaScript suites passed. No prior successful long playback or RuTor test was repeated for this metadata-only change.

The new bundle was installed only into the QA Flatpak store and the installed OSTree commit matched. The documented XWayland options used the normal Flatpak application entry point, with additional QA-only network isolation, local resolver and synthetic migrated 50-card snapshot. KDE first frames arrived at 513.3 ms, scroll-frame p95 was 21 ms and timer p95 was 14 ms. SQLite integrity, library rows, metadata, playback history and original settings matched. The harness ended at its time limit. Full playback, real-profile use and normal product networking were outside this final smoke; the prior c9284e4 own-video backward seek and normal close remain separate evidence.

Owner decision at 18:16 EKT: native Wayland frame-order work is deferred from 1.0.2. The recorded compositor and standalone reproductions remain available. No further native testing, default backend change, or proxy policy change in the app. XWayland is the tested compatibility path. The current GStreamer security gate is separate.

- Seven desktop JS controllers passed after the handoff. Cargo fmt completed. NSIS /WX compiled the initial localized script in a syntax-only staging directory with an old binary; this is not the final handoff package. New Windows Cargo results and install/upgrade/uninstall/cancel, DPI and localization acceptance remain pending; old range and ETL results do not qualify this source. Linux QA provenance stays a282a3f and NOT READY pending GNOME 50 GStreamer.

- Final NSIS script (11a8129) additionally passed makensis /WX with placeholder inputs. It validates script/layout declarations and embedding, not DPI, installation, or dynamic page behavior. No test installer was run on the host. Locked fetch populated the separate registry cache and Cargo began the offline test command.

- Windows handoff: release build passed, 105 Rust passed/9 ignored, Clippy completed with 16 nested FX-Torrent warnings, seven JS suites passed. Current NSIS SHA-256 736d8c6c6165cc6b5c53a9d73600b0b363d82361566a4451afb5e3497ec72d47 (source 11a8129). Dual-session Range passed in 223.29s, peak 1,511,522,304 bytes. FFmpeg sample passed. Live owned fixture reached 18/18 and stored one watched row (SQLite integrity ok). Seek/audio switch/restart/normal exit remain unverified. WPR FileIO returned access denied 0x80070005. Prior disposable Sandbox proved v1.0.1 registration; guest script policy blocked .ps1. New session uses official wsb CLI with no policy changes.

- Windows Sandbox silent installation of published 1.0.1, update to verified 1.0.2 and uninstall passed using normal wsb CLI, with no guest policy change. Registration showed 1.0.1 then 1.0.2 and the executable was absent after uninstall. Logical comparison of the baseline, upgraded and uninstalled snapshots found SQLite integrity ok, matching catalog, the owned-qa.mp4 6/18 history row and settings. Evidence ../rc-102-handoff-sandbox/output. This did not test interactive installer pages or application launch inside the guest.

- Interactive NSIS follow-up: invoked the verified installer inside the disposable Sandbox via wsb ExistingLogin. Host exposed two generic Sandbox windows and the Computer Use accessibility bind expired. No installer-only capture or safe verified input target was available. RU/EN, DPI, cancel and language retention remain unverified. No host setup or system settings change.

- Windows current NSIS binary SHA 96c2a162... real ArtPlayer/WebView2 with isolated loopback diagnostic profile and owned dual-audio MP4: forward 12.75 s, backward 5.42 s, audio=2 playlist requested and playback continued at 6.49 s. Player closed twice, app exited 0 twice. After restart restored 6/18 s; SQLite integrity ok, launch count 2. Logs ../rc-102-playback-final/initial.log and resume.log. FileIO ETL remains unverified (WPR 0x80070005).

- NSIS 3.13 reproduced mojibake in the default ACP preprocessing of the original BOM-less script. Explicit UTF-8 recovered the exact prompt and labels; adding UTF-8 BOM to installer.nsi made default preprocessing preserve the language dialog, both entries and all eight LangStrings. CI guard invokes the actual NSIS preprocessor. Full /WX build succeeded. Installer source 346d55f; app binary unchanged from 11a8129; new package SHA-256 2e7fc57e4b6665414b9cfef410d2d2feb7fbdba3f7490fa0377b5f63e8f0e5c7. Separate Sandbox launched, guest accessibility unavailable, so visual acceptance remains pending.

- Owner observed corrected Cyrillic, readable Russian Welcome and Directory pages, and successful Russian clean install in the guest on SHA 2e7fc57e. Guest read-only verification reported installed executable SHA 96c2a162..., version 1.0.2, installer Language 1049 and a desktop shortcut. Components labels clipped in that package. New installer source 716b151 uses standard MUI2 no-description full-width tree and shorter labels. NSIS 3.13 /WX and eight-string/two-language guard passed. New SHA-256 cb51992eb0eaef06f709944e04a5bb4d548a291f114ea151c6f8023da33f816f. Visual acceptance of the changed tree, English, cancel and alternate DPI remain pending. Checked README relative links, preserved download block and all 17 generator tests.

- Rechecked the latest Flathub branch and verified both Windows and Linux QA artifact hashes. Exact GNOME/Freedesktop source chain and the absence of matching backports in published patch queues are recorded in SECURITY_AUDIT.md. No new package, Linux GUI run or Sandbox session was necessary for this provenance check.

- Current AppImage QA build from b13afd5 completed offline in Ubuntu WSL with the locked dependencies and pinned tools. SHA-256 ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99 independently matched. Host GStreamer gate remains open. Kept all launch checks deferred at the owner's request, cancelled the queued Xvfb smoke before it could launch, and did not open windows or request approvals.

- Current AppImage b13afd5 isolated Ubuntu WSL Xvfb startup passed: SHA-256 ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99 verified, visible Xvfb window title Pirate Cinema 1.0.2, process alive until 25-second harness timeout. EGL render-device permission warnings appeared. Acceleration, playback and graceful exit were outside this check. Log ../rc-102-current-appimage-smoke.log. No host windows, WSLg or Sandbox launched.

- Final Windows NSIS SHA cb51992e: owner screenshots in disposable guest 860fa4cf confirmed readable bilingual language prompt and full-width three-item Components in RU and EN. English Welcome and Install Location also observed. Both runs cancelled before installation; guest read-only verification found no installed executable, uninstall entry or setup process. Observed resolution 2032×1142; screenshot resolution does not establish DPI. Other DPI not tested.
- Scoped no-media-path review of the actual Windows playback fixture: FX playback selects RAM storage (fx_stream.rs), FFmpeg sends MPEG-TS to stdout (web_stream/ram.rs), and the isolated data and WebView2 roots were on Z:. Post-run enumeration of 203 files in the test tree found no named media segment/playlist/video, only the explicitly generated 158-byte owned.torrent descriptor among checked suffixes. This does not observe temporary files or system-drive writes and does not replace ETL. WPR remains blocked by 0x80070005.

- Dry run independently matched NSIS, current AppImage and QA Flatpak SHA-256, verified latest GitHub v1.0.1 assets and inspected the tag workflow. No tag or publication. Checked installed trace tooling without starting recording or prompting for UAC.

- Release guard unit test verified exact three-asset staging and rejected missing runtime/Windows/AppImage approvals, wrong source/runtime, extra QA artifact and changed payload. Download Center filters explicitly QA-labelled releases and assets. Both Python test suites passed locally; no tagged CI workflow ran.

- Release guard review: approval now matches a SHA-256 fingerprint of the Git candidate tree excluding the approval file itself. A stale fingerprint is rejected in the synthetic test. Required third-party notices are staged and checksummed with the packages. Official workflow paths were inspected; no tagged CI executed.

- Secret audit: verified Gitleaks checksums, both local histories, candidate checkout, unreachable blobs, three unpacked packages and 56 isolated QA files. Sanitizer synthetic regression passed. The pinned FFmpeg string-scan signatures remain review items. No application/UI regression rerun.

## CachyOS AppImage handoff verification

All 11 listed checksums matched on the read-only NTFS source and Btrfs copy. Git bundle verified and imported into a separate repository from integration checkpoint 04f3191. AppImage b13afd5 first emitted WebView frames and played the owned clip after extraction in private Xvfb on CachyOS; SQLite integrity passed and 8/18 seconds were persisted. The normal AppImage launch stopped in the host AppImageLauncher integration in this private environment, and normal close was not verified. Physical KDE, seek, track switching, fullscreen and reopening remain part of the one owner acceptance run.

Follow-up private Xvfb run checked two previously missing observations. The owned clip played in the extracted AppRun. The running process namespace mapped host GStreamer 1.28.10 and libgstvideoparsersbad.so from /usr/lib. The run did not show libgstmpegtsdemux.so in its sampled process maps. A targeted WM_DELETE_WINDOW was sent to the QA window and the app exited with code 0; SQLite integrity passed and 4/18 seconds persisted. Physical KDE, native AppImage launcher, seek, track switching, fullscreen and reopening remain outside this run. Evidence is in apprun-lifecycle.Qz31YI4l.

Repeated AppRun in private Xvfb with a copy of the previous synthetic playback history and a freshly started loopback seed. The player emitted seeking/seeked at 4.000 seconds, then playing at 4.026 seconds. It exited with code 0 on WM_DELETE_WINDOW, persisted 8/18 seconds, and SQLite integrity_check returned ok. This verifies restoration of the saved playback position through the owned fixture; it does not exercise user-initiated bidirectional seek or native desktop presentation. Evidence: apprun-resume.bbEs1vEq.

AppImage b13afd5 HTTP Range smoke in a private loopback/Xvfb AppRun session checked 64-byte ranges at offset zero, midpoint and end of the owned 560171-byte fixture. All returned HTTP 206 with exact Content-Range and identical bytes. The app closed with exit 0. Evidence: apprun-range.PIfn3aH5. The 1536 MiB source cap is unchanged; this short clip does not measure saturation.

Private Xvfb playback controls on current AppImage b13afd5: pointer seek through the progress bar completed at 11.936 s and then at 4.905 s (both ready state 4). The separate audio/fullscreen control showed the player selector change from track 1 eng to track 2 rus on the owned clip and logged fullscreen_request true followed by false. Both runs closed with exit 0. No audio output was recorded and no physical compositor state was asserted. Evidence: apprun-controls.PlHF8tll and apprun-audio-fullscreen.mrHKbMnI. Physical KDE XWayland remains the acceptance environment.

Current AppImage b13afd5 private Xvfb scroll with 600 synthetic catalog cards and history rows: 240 scroll events, frame p95 22 ms (282 samples), timer p95 16 ms (94 samples). Settings, library, metadata and history matched the fixture. SQLite integrity passed and the app closed with exit 0. Evidence: apprun-scroll.D8UsnvTa. These values apply to the private virtual display.

## Offline buffer-ledger check

- Reviewed the four `desktop-rust/src/ram_budget.rs` unit tests and the related FX ledger assertions. `ram_budget.rs` caps the shared ledger at `HARD_LIMIT_BYTES = 1536 * MIB` with a 32 MiB headroom reserve at the hard cap. `fx_stream.rs` charges two 688 MiB caches, two 32 MiB picker arenas, 64 MiB of HLS slots and 32 MiB headroom against the same 1536 MiB ledger, and its related tests assert the 1536/32 MiB headroom and bounded reservation/release behavior. The ignored `large_owned_fixture_streams_and_refetches_evicted_bytes` test was inspected in source but not run in this step; it requires an owned fixture larger than 1536 MiB.
- Ran one minimal offline buffer-accounting test command from HEAD `e3265d3` using the existing sibling `../target` and the pre-populated offline registry in `../cargo-sec-advisory`:

```sh
RUSTUP_HOME="$PWD/../rustup" CARGO_HOME="$PWD/../cargo-sec-advisory" \
CARGO_TARGET_DIR="$PWD/../target" \
PATH="$PWD/../rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH" \
cargo test --locked --offline --manifest-path desktop-rust/Cargo.toml --lib ram_budget::tests
```

- Result: `Finished test profile [unoptimized + debuginfo] target(s) in 0.23s`; all four tests passed (`4 passed; 0 failed; 0 ignored; 0 measured; 99 filtered out; finished in 0.00s`):
  - `ram_budget::tests::small_limits_keep_allocatable_space_and_bounded_arena`
  - `ram_budget::tests::ledger_never_exceeds_allocation_limit_and_releases_cleanly`
  - `ram_budget::tests::user_limit_is_clamped_to_agreed_cap`
  - `ram_budget::tests::lowering_limit_stops_new_reservations_until_live_bytes_drain`
- An earlier attempt against the older sibling `../cargo` registry stopped offline on missing `cookie v0.18.3`; no download was attempted. The existing `../cargo-sec-advisory` registry already contained the dependency, so no new full build or dependency download was needed. This is a unit-ledger result only: it does not establish actual process memory use, RSS, or real 1536 MiB saturation. Manual KDE/Flatpak/runtime/FFmpeg gates remain open.

The existing loopback-only run of large_owned_fixture_streams_and_refetches_evicted_bytes finished successfully in 253.16 seconds, verifying streaming past 1536 MiB, eviction and refetch. Peak charged buffer bytes for one session were 755761152. This is the test ledger's peak, not whole-process RSS. The same run passed four ledger tests and the buffer/headroom test. Log: FX_BUFFER_TESTS.log in the local CachyOS handoff.

Owner-authorized visible KDE XWayland run used the extracted AppRun from the verified b13afd5 AppImage and a separate QA profile. Window 1440 × 900 appeared, the owned clip reached playing, the app exited 0, and SQLite retained 18/18 seconds with integrity ok. No seeked or fullscreen_request events and no saved audio selection were observed. Those controls, normal AppImageLauncher entry, and subjective physical frame smoothness remain unverified in this run. Evidence: cachyos-handoff-04f3191/kde-final.fwfAVkly.

Owner confirmed visibility of the persistent QA window on physical KDE XWayland (XID 27262979, desktop 0). The owned long clip played and the built-in backward-seek probe moved from 30.028 s to 10.065 s. Scroll input moved the page. Attempted pointer seek and audio/fullscreen controls did not yield confirming events or persisted audio selection. QA window remains open. Subjective output awaits owner observation.

Owner observation at 08:17 EKT for the visible XWayland AppRun session: no visible frame jumps. Audio was not confirmed. Physical pointer seek, audio selection and fullscreen transitions lacked confirming events. The QA window closed via WM_DELETE_WINDOW; the scoped runner returned 0 and SQLite integrity was OK. No restart. Evidence: kde-observe.k65eZlJq.

KDE XWayland audio follow-up: the owner did not hear the QA tone. The measured QA PulseAudio sink-input was unmuted and uncorked, routed to IEC958 with a nonzero monitored peak of approximately -35 dBFS. The physical speaker output and exact cause remain unverified. No system sound settings were changed. The QA process closed normally with runner exit 0.

- Rechecked the preserved QA bytes against the handoff manifest, including NSIS `cb51992e`, AppImage `ea6f8268` and QA Flatpak `9c26698a`. No package or playback regression suite was rerun. Owner-reported Linux evidence at `ec6bb77`: KDE XWayland, 432 seconds without frame spikes; nonzero audio on IEC958 while NVIDIA AD107 was expected. The report does not establish NVIDIA output or bind the Linux source and host GStreamer to the exact AppImage SHA. Native Wayland remains deferred.

- FFmpeg 9.1 QA NSIS compiled with NSIS /WX (61,332,287 bytes, SHA-256 `4d38bc2399df142cd721525d3c21a86ecde919be7a4d2ef8c176ecb42931f7f6`). 7-Zip extraction verified the app binary, FFmpeg and notices against staging. The extracted FFmpeg accepted the RAM bridge's software encoder options on the owned H.264/AAC fixture served over isolated loopback. Three in-memory MPEG-TS outputs at starts 0, 12 and 3 seconds decoded successfully with audio maps 1, 2 and 1. Four HTTP 206 responses were observed. This was the FFmpeg subprocess path, without ArtPlayer/WebView, an installer run, NVENC runtime coverage or a full system-drive FileIO trace. Local harness and build receipts are in `../ffmpeg-91-qa`.

- Actual application QA from the extracted NSIS SHA `4d38bc2399df142cd721525d3c21a86ecde919be7a4d2ef8c176ecb42931f7f6`. The process image path matched the packaged FFmpeg 9.1 executable (SHA `ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07`) on both sessions. WebView2 CDP confirmed 480×270 video advanced to 12.31 s after a forward seek and 5.42 s after a backward seek; HLS switched to audio stream 2 and continued to 6.33 s. Both app exits were normal (code 0). After restarting, ArtPlayer resumed at 6.05 s. SQLite integrity was OK, position 6 and duration 18. Evidence `../ffmpeg-91-qa/live-20261230-084132`. Earlier harness attempts did not pass the new-profile onboarding screen. The passing run used synthetic settings and a local migration marker. This exercised the extracted application, without invoking the installer or testing higher DPI or full C: FileIO.

- Silent install/upgrade/uninstall PASS in disposable Windows Sandbox guest `09258824-0491-4682-8b4b-c1eb7e0ca4fb`. Verified published baseline installer SHA `387dc2ffc659ae9555833cd2f3ea6bb3ca24649eac9b47b2f55c3ace3a407850` and QA installer SHA `4d38bc2399df142cd721525d3c21a86ecde919be7a4d2ef8c176ecb42931f7f6` inside the guest. Registration progressed from 1.0.1 to 1.0.2. The installed app and FFmpeg matched the QA build receipts. Uninstall removed registration and binaries. SQLite and settings seeded in the guest were verified byte for byte after uninstall. The guest was stopped on completion. Evidence: `../ffmpeg-91-sandbox-qa/output/native-result.txt` and accompanying hash and comparison files. An earlier PowerShell guest script was blocked by the guest execution policy; the passing run used native installers and standard guest commands with no policy changes. Standalone clean installation of the QA package, another DPI and full C: FileIO were outside this test.

- Source-built FFmpeg 9.1 executable SHA-256 `6033d6b7e84c7cee3d74138b5196fcf0272889608bfe6b13c244b3fe5332a957`. The QA NSIS compiled with /WX, 42,524,803 bytes, SHA-256 `b4ee1c9244ddd42a411f493dbd18f208b04664c74d7034fc1e525c7542fd2f98`. 7-Zip extraction matched the app, FFmpeg and notices against staging. The software bridge replay decoded all three in-memory MPEG-TS outputs and observed four HTTP 206 responses. Encoder and demuxer listings covered libx264, AAC, NVENC, WebVTT, HLS, Matroska/WebM, MOV/MP4 and MPEG-TS. HTTP, HTTPS and pipe were present.
- The application extracted from that exact NSIS used the checksum-verified FFmpeg sibling in both real ArtPlayer sessions. Forward and backward seek played at 12.26 s and 5.30 s, audio stream 2 played at 6.37 s, and restart restored position 6 of 18 s. Both app exits were code 0 and SQLite integrity was OK. Isolated evidence: `../ffmpeg-source-win64-qa/live-20261230-091654`. Neither the full Windows FileIO trace nor an installer run of this new source-built package is covered.
- NVENC one-frame tests on this Windows host passed at 1920×1080 and 3840×2160 on both the previous Gyan and source-built FFmpeg. Both binaries rejected the application's current 128×128 probe for a minimum frame dimension, so this host can incorrectly fall back to software even when encoder startup at UHD succeeds. No application behavior was changed in the dependency QA candidate.
- Previous Gyan QA installer SHA `4d38bc2399df142cd721525d3c21a86ecde919be7a4d2ef8c176ecb42931f7f6`: clean install and uninstall passed in fresh Sandbox guest `a22d49c4-e883-4d0c-a67a-fca52548af3f`, including 1.0.2 registration, installed FFmpeg hash and removal of registration and payload. The test did not observe a titled app window in the guest. Alternate DPI was not exercised. Evidence `../ffmpeg-91-clean-sandbox-qa/output/result.txt`.
- Ubuntu WSL 26.04.1 reports FFmpeg `7:8.0.1-3ubuntu2`, GTK `3.24.52-0ubuntu1`, WebKitGTK `2.52.6-0ubuntu0.26.04.1` and gst-plugins-bad `1.28.2-1ubuntu1.2`. Both inspected GStreamer plugins reported 1.28.2 and loaded from `/usr/lib/x86_64-linux-gnu/gstreamer-1.0/`. Both required fixes were not verified in that package, so no additional AppImage playback acceptance was performed in WSL.

- Windows NVENC QA from app/installer source `2f3f660`, NSIS SHA-256 `9d9b0744f75d619b6c61519a061f7941a5128487ea4431b4b77fe10f1091cd5d`. Package size 56,457,878 bytes. Extracted FFmpeg, app, notices and source archive matched staging; source archive SHA-256 `ff42a5fc6fa19b9ec1d666b2a3a50e2078b539b317ff300b89ac32cc4635b965`. On RTX 4060 driver `32.0.16.2147`, the prior 128×128 probe exited -22, and 640×360 exited 0. Targeted Rust regression failed first and passed after the probe fix. The final targeted web-stream suite passed seven tests, fmt passed and Clippy passed with existing warnings in the vendored dependency. The broader Rust run reported 106 passed/9 ignored and the relevant JS controllers and release asset tests passed.
- A local diagnostic shim wrapped the exact app/FFmpeg binaries extracted from the candidate. On an owned FX-Torrent 3840×2160 fixture, logs recorded successful h264_nvenc HLS segments, both seek directions, alternate audio, normal exit and SQLite resume at 6/18. In a separate fresh profile the shim returned 79 only for hardware MPEG-TS encoding after a successful probe. The app retried successfully with libx264, kept 3840×2160, and passed the same seek/audio/resume checks. The shim is excluded from all installers. Evidence: `../ffmpeg-source-win64-qa/live-20261230-093037`, `../ffmpeg-source-win64-qa/live-20261230-093116`.
- The source-built binary converted an owned ASS text cue to WebVTT with its timing and text. The application loads local SRT/VTT through WebView; JS subtitle tests passed. ASS burn-in through libass is outside the current app workflow. The Windows tag workflow was parsed locally and the release asset regression passed. No tagged GitHub run or approval was executed.

- The final NVENC QA NSIS passed clean install/uninstall and 1.0.1→1.0.2 upgrade/uninstall in guest `56c80b60-3eee-4ee6-9f10-4ac9d0a64ac6`. Guest checks matched the source archive, FFmpeg and app hashes. Registration/payload removal and byte-identical synthetic profile preservation passed. Alternate DPI and full C: FileIO remain open.
- Ran the checked-in Windows FFmpeg CI recipe end to end on the local Ubuntu WSL toolchain. It reproduced the exact FFmpeg executable SHA-256 `6033d6b7e84c7cee3d74138b5196fcf0272889608bfe6b13c244b3fe5332a957`. The recipe generated an independently packaged source archive SHA-256 `edba937155d3899003a7de8986d617e720d6e5e0da4005be2c6cc1545d857202`. Its three internal source hashes matched. Local NSIS localization verification preserved the language dialog and eight localized strings. The hosted runner's precise toolchain and bytes remain to be verified in an approved dry run.

- Launch-free release check: `test_release_assets.py` passed. Windows NSIS SHA `9d9b0744f75d619b6c61519a061f7941a5128487ea4431b4b77fe10f1091cd5d`, AppImage SHA `ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99` and QA Flatpak SHA `9c26698a6ef66a08cebcd9fc38e67cdaadfcf16ce710f6417cc7f0a684e8a1cf` all matched. The AppImage is from b13afd5 and does not qualify 8d42523. WSL now reports gst-plugins-bad 1.28.2-1ubuntu1.3. Its installed changelog did not identify CVE-2026-125674 or CVE-2026-145196. No playback acceptance was performed in WSL. DPI and full C: FileIO evidence remain open.

- Alternate-DPI guest `c8dfdafe-4141-40de-93cc-5fa0d66cbbd9` is connected with networking and clipboard redirection disabled. The host-verified NSIS SHA is `9d9b0744f75d619b6c61519a061f7941a5128487ea4431b4b77fe10f1091cd5d`. Installer launch, measured guest DPI and cancellation on this guest are pending.

- The owner reported that Windows Sandbox would not allow changing display settings in the connected QA guest. Alternate DPI was not tested. No host display settings were changed.

- With owner authorization, confirmed that the installed Windows copy is 1.0.1 and closed, with host AppliedDPI 120 (125% configured). A private NTFS backup on Z: verified 247 file checksums and four SQLite databases; rollback instructions accompany it. The checksum-verified QA installer was opened for visual inspection only. Installation is pending separate owner confirmation.

- Stable allowlist tests passed for Windows/AppImage and rejected both Flatpak QA and release groups. The optional Flatpak verification path still denies missing or mismatched runtime approval. Download Center tests passed with Flatpak filtered even if present on the stable GitHub release. Hosted CI and publication were not run.

- Real Windows upgrade completed after the owner ran the installer. Registered version 1.0.2. Installed app, FFmpeg and corresponding-source archive matched the exact QA payload checksums. Setup exited and the owner-launched application process was present. A Russian Welcome screenshot at the configured 125% showed fully readable text. This screenshot does not establish EN or other pages at 125%.
- Stable private SQLite snapshots before and after the upgrade both passed integrity_check. Library, per-file history and torrent metadata row counts matched. Settings file remained present. Personal record contents and profile data were not included in this report. Owner's interactive library/history confirmation and owned-media playback on the real installation remain pending.

- Owner confirmed that the installed Windows 1.0.2 displayed the existing media library and history and began playback with FX-Torrent active. This confirms live startup only. Smoothness, seek, audio and C: FileIO were not established by that observation. No personal media names or links were recorded.
- Static release review confirmed that tagged stable publication downloads only the exact Windows/AppImage artifact groups, while Flatpak QA is manually dispatched and absent from the stable Download Center. The candidate acceptance file remains unset. Previous 19 passing tests were not repeated.

- Owner's manual acceptance on the real Windows installation: forward/backward seeking worked, with buffering described as longer than the 1–3 s comparison and noncritical. This was an observation without timing instrumentation. Audio stayed synchronized and no frame jumps were observed. On the host at 125%, Russian Welcome and Finish were visually confirmed. Other pages and languages at this scale were not confirmed. Full C: FileIO evidence remains open. No personal media names or links were recorded.

### Final CI AppImage acceptance on physical CachyOS (30 December)

- GitHub Actions run 52738640809 built the AppImage from `1687d0d762697f0e3403c6a81a03c45518915773`; artifact size 14,350,840 bytes, SHA-256 `095dc0a1e24c9616dc20beffcffb591cf78415f2577fc26c8f0e39674494b716`. Linux and Arch smoke jobs completed successfully. Artifact manifest verified against the actual bytes and source commit. The AppImage runtime was extracted at its verified SquashFS offset; its AppRun used an isolated profile, local owned fixture and XWayland. `ldd` had no missing libraries.
- Physical host: GTK3 3.24.52, WebKitGTK 2.54.6, FFmpeg 9.1, GStreamer core/base/bad 1.28.10-3; h264parse and tsdemux reported 1.28.10 from `/usr/lib/gstreamer-1.0`. App-specific audio was routed to NVIDIA AD107 HDMI sink 53; the default system sink remained IEC958. The owner confirmed audible audio and no visible frame jumps, and reported Rutube playback also worked. The owned fixture played and a backward seek to 3.78 s completed; samples included zero reported dropped frames, two fullscreen requests. Normal application exit 0 and isolated SQLite integrity `ok`. External torrents over VPN were not independently qualified; native Wayland remains deferred. No user media or profile data was collected.
- Separate Flatpak QA workflow 52739779667 successfully built source `8895201202c04db169ba97edd43de7daebb4b28a` after forcing the Ayatana CMake installation libdir to `/app/lib`. Artifact `Pirate-Cinema-QA-1.0.2-x86_64.flatpak`, 8,509,672 bytes, SHA-256 `d5900d50e6733e228d386ef4ef32336359f48e8dba162df3433296d1c2f91ccf`. Provenance and checksum list matched, runtime `c82961acd1b26075a73bb98ccffcbee2f6d7ce52bbd0888bdf616b0b073e06a0`. The QA README includes both unresolved GStreamer advisories. This is experimental and not qualified for stable publication; the exact QA bundle was not installed in the user's profile.

### Desktop cached-index alias benchmark (31 December 2026, Windows 5700x)

- Locked default desktop dependencies; CARGO_TARGET_DIR on Z:, two build jobs, local model unloaded during Cargo. Before changes: 30,000 generated rows, three serial queries median 1309 ms (1279, 1303, 1309, 1330, 1337).
- Paired rerun with identical synthetic fixture and alternating serial/batch order: two queries serial [796, 809, 813, 821, 828] ms, batch [439, 442, 443, 443, 451] ms; three queries serial [1273, 1286, 1288, 1293, 1298] ms, batch [502, 510, 510, 511, 511] ms. Exact grouped result equality and per-query 60-result bounds asserted. Debug, warm generated input; no external index download or media access.
- Embedded tests cover case-insensitive words, invalid magnets, cached aliases with invalid input, overlapping groups, duplicate hashes with different ranks, stable ties, corrupt cache fallback, and pruning. Desktop entry point coverage includes the selected cached source, year filtering and first-group hash precedence using a disposable profile. Existing desktop engine tests also executed. The existing network/synthetic playback test requiring an explicitly isolated loopback namespace was left ignored on Windows.
- No claim about first-result network latency, cold download, actual tracker response time, Linux/Android runtime, or a release. No external trackers or real media were fetched. No dependencies or lockfile changes.
- Final default Windows desktop build completed successfully (cargo build --locked --offline --bin pirate-cinema, 1m01s); generated debug executable 60,100,096 bytes. Selected embedded and desktop engine tests succeeded before the build. No installed application or live user profile was changed. cargo fmt check and git diff check passed.

### Cloud desktop search and VPN resilience (31 December 2026)

- Debian 13, Rust 1.101.0, locked dependencies. `cargo test --locked --offline --no-default-features --features torrent-engine --lib`: **80 passed, 0 failed, 7 ignored** (49.21 seconds). Headless FX engine feature explicitly enables its Axum dependency; HLS diagnostics are empty when the desktop service is not compiled. Tests include simulated interrupted cold download, concurrent cold search, cache invalidation, partial CSV pagination, Torznab capability reuse and overlapping alias requests when one fails, loopback playback, and peer disconnect recovery. No protected media or external torrent index was fetched.
- `node --test desktop-rust/tests/*.cjs`: 7 suites passed, zero failures.
- Separate deterministic warm-cache benchmark, 30,000 synthetic rows, five samples: uncached streaming scan median 587,070 microseconds; cached repeat median 74 microseconds; exact result equality (60 results). This measures repeated local queries, not cold downloads, new queries, or network searches.
- Separate Torznab test passed with all HTTP(S)/ALL_PROXY variables pointed at an unavailable loopback port and NO_PROXY unset (0.35 seconds). It confirms the literal loopback exception and successful results despite an alias HTTP failure. Internet destinations still use the default proxy and system VPN routing; no VPN bypass/fallback was added.
- `cargo check --locked --features desktop --bin pirate-cinema`: blocked by missing cloud GUI development package (`gobject-2.0.pc`, required by `gobject-sys`); desktop binary, UI first-result timing, a real TUN VPN, and remote tracker availability are **not verified**. DHT DNS concurrency was compiled; actual live bootstrap reachability remains unverified. Next QA: Windows and Linux desktop under no VPN and actual TUN with a lawful synthetic/public-domain torrent and the configured Torznab, including timeout, reconnect and seek.
- No installed application, user data, live VPN settings, GitHub main branch or Android checkout was changed.

### Cloud desktop build and tracker recovery (31 December 2026, second stage)

- Restored the prior cloud checkpoint from its verified patch; source tree matched `aa149213ad709a993533c2d21aa392e1a764b0b8`. Debian 13, Rust 1.101.0, official Debian signed archive packages extracted locally into an isolated SDK/sysroot; GTK 3.24.49, WebKitGTK 2.52.6 and GObject 2.84.4. No system-installed libraries or computer configuration were changed.
- Final `cargo build --locked --offline --bin pirate-cinema` succeeded in 19.91 s with all desktop features. Debug binary 536,427,288 bytes, SHA-256 `7acde66560d8327f9670895c623f09aa219565f538a002305d6daa28544f3d1d`; dynamic library resolution succeeds with the local sysroot. No installer/AppImage/Flatpak release built or published.
- Final `cargo test --locked --offline --lib --bin pirate-cinema`: 107 library tests and 19 binary tests passed, zero failures, 12 ignored combined (including explicitly separate long-running automatic-retry integration). Library run 67.33 s. JS controller suite 7/7 passed. Headless regression suite also passed 82/82 active tests before the final timing-only refinement.
- Dedicated loopback HTTP test verifies no speculative HEAD, seven consecutive errors disable the tracker, a successful response restores it, and one later error does not disable a recovered tracker. Also passes with all environment HTTP(S)/ALL_PROXY variables set to an unused loopback address and NO_PROXY empty. External traffic retains normal routing/proxy.
- Dedicated UDP test verifies real protocol exchange: old connection ID gives an error, a fresh handshake obtains a new ID, a stale datagram from the preceding transaction is ignored, and peer discovery succeeds. No external trackers or protected media fetched.
- Separate final automatic-retry integration test with real local HTTP server: seven failures, then server recovery; client automatically announced again, reactivated the disabled tracker and published the new peer after 29.99 seconds without user action. This tests a simulated outage, not the owner's live TUN. Successful announce intervals remain at least 60 seconds; failed retries are cooldown-limited.
- Full desktop window runtime was blocked by the cloud's restriction on AF_UNIX sockets (both pathname and abstract sockets return EPERM; TCP loopback is allowed). Xvfb with external TCP listening disabled failed before opening a display even after a permitted retry. `/dev/net/tun` is unavailable. Actual Windows/CachyOS TUN and interactive UI timings remain unverified. Next QA: verify real search first-result timings before/after, with no VPN and actual Throne TUN; disconnect/reconnect mid-session using a lawful synthetic/public-domain fixture, verify no route bypass, verify playback and seek. Do not start Flatpak warning remediation until acceleration is successfully validated (owner request).

### Desktop 1.0.3 release preparation (31 December 2026)

- Owner tested the previous optimized Windows 1.0.2 candidate with actual TUN VPN: search and adding were faster by subjective report, and playback of a known working distribution succeeded. One other distribution had a transient local FFmpeg input I/O error. No universal speed claim or guarantee of availability. The exact final installer still requires validation.
- Native CachyOS 1.0.2 Flatpak QA built from source tree b555b051d9be189942f807f46c82ae64f8104a7e: 18,005,872 bytes, SHA-256 d88295cd47e9eb0f2bf26654db6eb9fa20d1fabc1fd20ac028237401efa532ec. Twenty-seven tests, fifteen GStreamer plugin checks, WebKit linkage, MPEG-TS and HTTP HLS smoke tests passed. Installed app checks repeated; actual GUI playback not accepted. The package is QA only.
- Restored the five patch commits on Windows and confirmed that the Git tree matches the native QA source exactly before bumping the desktop version. Rust formatting, six JS controller scripts and eight Python packaging tests passed; the lockfile resolves pirate-cinema-core 1.0.3. CI and acceptance of the new artifacts remain pending.
