# Linux stabilization progress

- Public main was 5590f8bef3b554283282a8dcc6d782fc7560f830. It updated the download center for 1.0.1; the published tag at 21635d0783f6bd7bb1185bb0aee0f26676d0316c holds the FX-Torrent release source. Created the local feature branch from public main and merged the exact tag commit without conflicts.
- Kept the dirty NTFS worktree intact. The status digest before and after the baseline setup was d9a117ab5b7a7e2e057501ec31ebb98a9b63dc071d7bd8af8fb3baec1d24ae67. The separate Btrfs tree protects the existing staged and unstaged work and keeps Linux build outputs off NTFS.
- Built the process sampling harness and added opt-in WebView timing. The original pre-reset profile has not been identified. The available profile is being compared to a new profile with the same SQLite library. A synthetic large catalog covers the long-list case independently.
- Verified on Flathub that GNOME 50 uses Rust SDK extension branch 25.08 and codecs-extra branch 25.08-extra. Runtime installation and sandbox checks are pending.

- Reproduced synchronous library preparation at a median 610 ms on the 600-card case. The optimized worker and on-demand cached posters reduced preparation to 55 ms in the two successful optimized runs; startup outliers still need tracing.
- Added SDK source packaging and staged AppImage backup import. Flatpak uses runtime FFmpeg/ffprobe and GStreamer; only the missing tray and xdo libraries are app modules.
- Added a Flatpak job and download classification without publishing. Bumped the local candidate to 1.0.2. The release-quality build and repeat GUI tests remain in progress.

- Built both Linux 1.0.2 bundles and verified SHA-256. Verified real GUI launches on CachyOS and Flatpak on Debian 12 userspace with glibc 2.36. Cloud CI and Windows checks were not run.
- Repeated the 600-card test three times per variant in the unlocked CachyOS session. Poster preparation fell from 601.5 ms to 50.5 ms. The baseline did not report scrolling; the fixed build reached 22 ms p95 on XWayland. Native Wayland Flatpak p95 still needs investigation.
- Passed locked offline candidate tests and strict Clippy. The opt-in two-session test reached exactly 1441 MiB of charged buffer and returned to zero reservations. Local package playback recorded both progress and the selected Russian audio track.

- Found and cleaned ten timed diagnostic Flatpak instances that had survived their launchers. The harness now tracks Flatpak instance IDs, measures subprocesses, and waits for teardown. A targeted regression confirmed cleanup.
- Rebuilt Flatpak with bundled library and Cargo license texts. The executable is identical to the already tested build, and the final bundle passed the Debian 12 userspace smoke test again. Both final SHA-256 digests match.
- Wayland p95 remains approximately 71–72 ms on the 600-card case in both AppImage and Flatpak. Flatpak XWayland measured 23 ms after test-instance cleanup. No compositor workaround was enabled.

- Restored the build environment on Btrfs and ran three alternating Wayland app comparisons. Deferred poster rendering produced 75 ms median p95 versus 72 ms in the control. Removed the experimental toggle and stylesheet.
- Verified 1.0.1 → 1.0.2 AppImage upgrade on the same copied profile. The SQLite data dump matched and the upgraded app rendered its first frame.
- Verified AppImage playback, seek and normal close on a private Xvfb display with the owned loopback fixture. The app exited successfully and preserved position 6/18 seconds.
- **NOT READY.** Outstanding gates include Wayland frame pacing, GUI profile import, a Flatpak version upgrade and Windows/NSIS regression.

- Passed a Flatpak 1.0.1 → 1.0.2 upgrade using a QA-only build from historical application source. Both rendered under Debian 12 userspace with the same copied XDG profile and matching SQLite data dumps. Restored the final bundle in the isolated installation.
- Confirmed packaged Flatpak playback, paused seek from 7 to 14 seconds, normal close and persisted playback position under Debian 12 userspace.
- Test-driver scroll computation and a process-only GTK scale override did not reduce Wayland p95. The Wayland frame-pacing cause remains open.
- Prepared an isolated GUI migration fixture. The private Documents Portal failed its FUSE mount, so full chooser and restart confirmation require the normal desktop portal. **NOT READY** remains in effect.

## Native Wayland isolation checkpoint

- Completed the 0/50/600-card comparison on native Wayland. AppImage p95 was 16 ms idle and 69/70 ms with 50/600 cards. The standalone GTK control was faster, and minimal Dioxus/Wry reproduced 68 ms p95 for 50 cards in all three runs.
- The AppImage trace showed 68.4 ms p95 between top-level frame requests and 4.1 ms p95 before the matching callback. This localizes the observed delay to the request cadence and leaves the exact trigger in the embedded rendering path open.
- Documented optional per-launch XWayland commands. Package defaults and binaries are unchanged. The manual portal and Windows scenarios are in TEST_REPORT.md. **NOT READY** remains the release decision.

## Wayland embedding checkpoint

- Plain GTK, Wry with either loading path, and Wry in a Tao window stayed at 17–18 ms p95 on the synthetic 50-card catalog. The minimal Dioxus app still reached 68–70 ms after changing the timing transport and 68 ms with a statically parsed index.
- Native Wayland remains above the 35 ms gate. The probes and raw records are preserved, and application and package sources stay at the verified candidate version. **NOT READY** remains the release decision.

## Native Wayland fix checkpoint

- Found Dioxus's Linux renderer fallback after GTK initialization. The minimal Dioxus index with its full bridge improved from 68 to 18 ms after opting out.
- Code commit `10a3bf0` scopes the opt-out to the actual Tao Wayland backend after an overbroad prototype failed to render on XWayland. Three final pairs reached 18/23 ms native p95 at 50/600 cards and retained 22 ms p95 on XWayland.
- Native first frame and summed RSS increased past the 10% reference margin. New packages and source checks are running separately from the preserved candidates. **NOT READY** pending release acceptance and the remaining manual tests.

- Rebuilt both packages at `10a3bf0` and verified their SHA-256. The updated 600-card Wayland package runs measured 23 ms AppImage and 27–28 ms Flatpak frame p95. Flatpak UI timer p95 was 23 ms across its three runs.
- The rebuilt packages passed the owned Xvfb playback/seek/close case and the new Flatpak passed the historical-source upgrade under Debian 12 userspace. All 96 Rust tests and strict Clippy passed.

## Final package matrix checkpoint

- All 24 rebuilt-package frame samples passed at 50 and 600 cards across Wayland and XWayland. Native 600-card medians were 24 ms AppImage and 28 ms Flatpak. The latter remains at 23 ms UI timer p95 against the 20 ms target.
- Release-build comparisons confirm startup increases of 68.4/73.4 ms for AppImage/Flatpak. AppImage peak RSS grew 182.6 MiB and PSS grew 129.1 MiB. Flatpak peak RSS grew 63.7 MiB and remained within its relative margin. AppImage upgrade-copy SQLite rows matched.
- Linux and the overall release are **NOT READY**. Local artifacts and previous bundles are preserved. Normal chooser, native resource/timer criteria and Windows remain open as documented.

## Resource isolation checkpoint

- Three 0/50/600-card comparisons show that the fixed AppImage adds about 102 MiB tree PSS and 52 ms to first frame even with zero cards. The standalone host WebKitGTK control reproduced a 127.5 MiB empty-page PSS increase with native DMA-BUF.
- Flatpak uses WebKitGTK 2.54.4 and AppImage uses the host 2.54.6. The release-build startup, RSS and timer results remain recorded against their original gates. The renderer tests do not establish a safe app-side optimization or identify resident poster textures.
- **Linux NOT READY; overall NOT READY.** The owner must decide whether to accept the documented resource and timer exception for this candidate. The normal portal import and Windows remain separate checks.

## Owner decision checkpoint

- On 28 December 2026 at 08:06 Yekaterinburg time, Stanislav accepted the recorded resource and timer deviations for the tested CachyOS 1.0.2 candidate. The original targets are retained.
- Rechecked the rebuilt package hashes, build provenance, installed QA Flatpak commit and existing import fixture. **Linux NOT READY** pending one ordinary chooser import and restart. **Overall NOT READY** also pending Windows/NSIS.

- The normal desktop chooser import and restart passed with the corrected QA launcher. Read-only verification confirmed Owned QA fixture, 6/18-second playback, matching parsed settings, and an empty original playback history. **Linux READY on the tested CachyOS candidate. Overall NOT READY pending Windows/NSIS.**

## Windows integration checkpoint

Created codex/desktop-1.0.2-windows from the exported c13ed91 bundle. Carried over the two local RuTor changes from the 21635d0 worktree: release the search UI before background metadata and buffer compressed index reads. Both are shared code and require a Linux regression run for unified artifacts. Seven JS controller files passed. Windows Rust build and packaged acceptance are pending. Exported Linux artifacts retain their verified 10a3bf0 provenance. Overall NOT READY.

- Windows offline Rust tests passed (93/8). Release compilation, locked Clippy and the owned large Range test are in flight. Prepared the NSIS stage from the established Windows dependencies; ../rc-102-package.ps1 will package the successful release binary and record hashes. WSLg startup evidence recorded at e0035b7.

- Windows executable from e0035b7 and NSIS are built in ../rc-102-artifacts. Large Range and locked Clippy passed. Overall NOT READY pending successful isolated upgrade, full GUI acceptance/performance, and regression on Linux built from the integrated code.

- Updated the checkout root README and existing Download Center in df899fa. GitHub latest was verified as v1.0.1 with NSIS, AppImage and SHA256SUMS. Source notes distinguish the local 1.0.2 Flatpak. Ubuntu WSL locked all-target/all-feature tests, Clippy and native release build were started with their target directory on Z:.

- Ubuntu WSL native tests, Clippy, release build and local AppImage packaging completed for integrated RuTor source. AppImage launched in isolated Xvfb; physical WSLg remained deferred while the desktop was locked. Windows dual-session large Range and both FFmpeg preflights passed.

- Rebuilt Linux AppImage 62622a2 verified on WSLg Wayland and XWayland. Existing WebKit playback harness connected through locally installed Node.js and opened the owned fixture in isolated Xvfb; it reached its 100-second deadline before media metadata was observed.

- Confirmed the live loopback FX Range to FFmpeg/HLS pipeline and base WebKit codecs for the same synthetic source. No source changes and no rebuild of packaged artifacts. Temporary Rust example source and harnesses are kept outside the release checkout under ../.

- Added runtime-only WebKit Network/Console/media instrumentation in the isolated Xvfb harness. Connection and page traffic verified; failed to establish a Play click on the synthetic file in this run. No production change or package rebuild.

## Combined source CachyOS Flatpak checkpoint

- Built and installed an isolated QA Flatpak from a26d1c8 on Btrfs. The existing candidate bundles were preserved. The joined source contains the RuTor and native Wayland fixes.
- The 600-card smoke measured frame p95 29 ms Wayland and 25 ms XWayland. A supervised 60-minute playback/navigation test and restart remain pending. The new candidate is not release-ready.

- Preserved and checksummed both owner-session logs. Investigated persistent seek stutter and could not reproduce it in controlled local X11 and native Wayland playback. The unified QA Flatpak adds opt-in video diagnostics, corrects the fullscreen bridge, labels FX-Torrent timeout stages, and reduces the measured Flatpak Wayland titlebar from 48 to 40 logical pixels. Overall release remains NOT READY.

- Added opt-in pixel and PTS capture after the owner provided a phone recording with backwards displayed frame numbers. The controlled source, encoded segments, native WebKit readback and confident Xvfb screen samples did not show an unexpected regression. The synthetic positive control detected both reported reversals. Isolated nested KWin capture was unavailable. The QA package from faaa5d4 remains preserved. **NOT READY** pending localization of the physical presentation defect.

- The live warmed native Wayland run preserved the owner's 23:54:49 observation. All 123 WebKit pixel matches in the overlapping batch were ordered, as were the 7,191 matches across the run outside four planned seeks. The XWayland test-window recording showed no confirmed reverse order after reviewing five false matches. Native KWin window capture with owner selection is still needed. **NOT READY.**

- The consented Spectacle capture of the native Wayland QA window confirms visible backward frames before any programmed seek. Source timecodes 06.840 → 06.280 and 07.120 → 06.560 regressed in adjacent recorded frames while WebKit timing remained forward. The isolated renderer comparison still needs an identifiable capture of the test window.

KDE window recordings on 2026-12-29 reproduced stale frames with the default native Wayland renderer. A process-local DMA-BUF-disabled comparator did not show that frame-order signature in its short capture. See TEST_REPORT.md. Linux status remains NOT READY.

Standalone WebKitGTK control built and started playback on native Wayland and real XWayland with matching WebKitGTK 2.54.4. The remaining comparison requires authorized capture of the control window. Linux remains NOT READY.

Standalone XWayland direct MP4 capture passed frame ordering across its planned rewind. Native Wayland compositor capture is the remaining control comparison.

Native Wayland standalone Spectacle capture reproduced nine post-seek stale-frame candidates. Direct MP4 controls rule out an application-player dependency. See TEST_REPORT.md.

Built and verified Flatpak 8cc18e2. XWayland compatibility mode reached playback and showed forward frame order in its measured window capture. Native no-DMA-BUF started and sought but compositor output remains unverified. Linux remains NOT READY.

The direct RuTor search path is independent of remote metadata. The isolated compressed-index → loopback add regression and desktop binary tests passed.

8bd2486 Flatpak built, verified and installed in isolated QA. GUI RuTor search/add/duplicate and short actual XWayland playback on the 65-minute fixture passed. The one hour-long owner acceptance run is pending.

Owner accepted a shortened XWayland test (290.55 s process duration). Slow startup remains open. Initial defensive desktop review saved in SECURITY_AUDIT.md.

Checkpoint for Windows handoff: LAN remote hardening tested locally. Full security review and Windows NSIS acceptance remain open.

Local media and Torznab URL audit checkpoint saved. No rebuilt package yet.

Security candidate 86c5a76 built and passed short isolated XWayland playback and SQLite. No HLS capability URL was present in the two sampled logs.

OSV checked all 660 registry lockfile entries. Updated serde_json, quick-xml and bundled SQLite; 17 targeted tests passed. Fourteen package entries still need advisory reachability triage.

Dependency batch facc1e1 built; 108 Rust tests, JS, packaged local search/add and XWayland playback passed. Published runtime provenance leaves a media security release gate.

Watch startup instrumentation measured about 17 s in FFmpeg probe over FX on the long owned fixture. Test-peer TCP_NODELAY did not improve it. Next isolate plain loopback HTTP Range versus FX.

FX startup on the owned long fixture improved from 19.927 s to 14.743 s in the cold matched probe with a bounded small-piece prefetch window. Ten FX tests passed. Existing Flatpak unchanged.

Verified KDE frame geometry and the startup Flatpak from 4711c1e. Packaged Watch-to-playing was 15.377 s, Range 206 and backward seek passed. No app frame style changes.

LAN remote revocation implemented without changing the existing QR/HTTP protocol. Local duplicate report automation paused.

Pinned seven upstream GitHub Actions references and narrowed release token write access to publication jobs.

Verified default Flatpak Wayland-only socket exposure, kept explicit per-run XWayland. Fixed stale Linux preparation epochs and restored preflight source tracking with opaque HLS URLs; targeted unit and owned loopback checks passed.

Consolidated Flatpak 40e4213: 111 Rust tests and seven JS suites passed. Verified real XWayland playback, package GUI audio/bidirectional seeks and revocation, and owned A/B backend cancellation. Linux NOT READY.

Reviewed Desktop bridge, Linux backup limits and statically resolved the Windows dependency graph. Windows poster path validation remains in the Windows handoff scope.

Shared desktop restore bounds both backup JSON documents. Red/green regression and all 10 history tests verified. Build and verify a fresh QA Flatpak from this source, then compare clean and synthetic migrated profiles with matched 50/600-card catalogs. Linux remains NOT READY because of the GNOME runtime GStreamer security gate and native Wayland frame ordering.

QA Flatpak built from 8dce684 and verified in a separate store. BUILD_INFO, SHA256SUMS, build/test logs and the Xvfb profile smoke are under flatpak-qa-8dce684. Full regression passed (113 Rust, 7 JS files). The scroll runner exists; its four matched synthetic input profiles and comparative measurements remain pending. The NTFS mount is unavailable, so the new package and reports are saved on Btrfs.

Prepared the four matched synthetic catalog fixtures and PSS instrumentation. Physical XWayland comparison stopped on the clean 50-card control because no UI timing events arrived with the process running. Next distinct diagnostic is the prepared Debian Xvfb server or the known XWayland QA launcher with a verified mapped window and scroll instrumentation. Treat private Xvfb measurements as a control only. Keep the 8dce684 package and release NOT READY.

A mapped physical XWayland window was confirmed at 1440 × 900. On the same package the private Xvfb control proved the scroll instrumentation and explicit renderer flag work with an isolated network. The live session still receives only Rust startup. Next discriminating check: sample the test WebView's page and visibility state with a process-local inspector, plus KWin window activity, without capturing other windows. No meaningful matched p95 yet. Existing handoff bundle remains valid through 8ef68f7 and the QA package remains unchanged.

Completed the private Xvfb comparison on 8dce684. In the clean/migrated pairs, frame p95 was 20/21 ms (50 cards) and 23/22 ms (600 cards). With separate PID namespaces, peak RSS stayed within 1.0 MiB and peak PSS within 1.2 MiB per pair. All copied profiles passed data checks. This single matched comparison shows no material difference under Xvfb. No new package, no live KDE p95 and no release status change.

Confirmed the physical QA window was focused but blank. WebKit inspector registration was denied by the existing sandbox. Automatic approval review also rejected reproducing the earlier launcher with manifest network access because it could make external requests. That run was not executed. The next safe discriminating diagnostic is an opt-in startup marker at the Dioxus window callback and at the start of App, with a matching private Xvfb control. Keep the current sandbox and package; Linux remains NOT READY.

Diagnostic Flatpak cd1d81c and its checksums are saved. The matched 50-card control narrows physical KDE startup to after the Rust App begins and before the first diagnostic future runs. Xvfb emitted all expected events. Absolute live-session p95 and the exact cause still need evidence. The verified QA artifact and the older source-8dce684 comparison artifact are retained.

Physical KDE confirms tray setup and the root App's first render both return. Dioxus 0.7.10's handle_initialize_msg rebuilds the VDOM and sends the edits, then schedules Poll; poll_vdom waits for edits to flush before polling tasks. The local edits server binds 127.0.0.1. Next useful distinction is whether the edits socket connects and initial edits flush, versus the event-loop poll not running. Inspect loopback socket states/counts or add opt-in boundary markers, never log the edits URL or session key. Neither mechanism is proven yet. No package behavior change, Linux NOT READY.

Matched socket observation on f562822 narrows the KDE QA stall to before sustained connectivity of the initial Dioxus edits channel. Real KDE yielded a listener but no established server-side connection in four samples; private Xvfb showed one established socket and first frames. No app or dependency changes. Do not retry the same launch without a new observation, and do not weaken network or Flatpak restrictions. No live KDE p95 and no release status change.

Isolated physical KDE QA can now reach WebKit and measure scroll. A/B on f562822 linked the stall to default GIO resolver lookup in the network-isolated harness; the local dummy resolver restored the loopback connection without changing permissions. One clean 50-card control recorded 22 ms frame p95 and 15 ms UI timer p95. Next concrete step is the matched clean/legacy-history 50/600 KDE comparison under the same QA-only flag. Normal sandbox defaults remain unchanged; Linux remains NOT READY.

Completed the physical KDE matrix on f562822: frame p95 21/21 ms at 50 and 24/24 ms at 600; timer p95 17/16 and 21/21 ms. All data checks passed. Separately bounded the Torznab connection-test capabilities response and verified eight targeted tests. The package was not rebuilt for that source-only change. The previously checked GNOME 50 runtime gate and native Wayland remain open, NOT READY.

Consolidated Flatpak c9284e4 built, SHA verified and installed in QA only. Full Rust/JS and explicit synthetic RuTor passed. Repeated isolated KDE 600-card pair and owned backward-seek/close succeeded. The 21ms exact timer p95 did not repeat (23/19ms). TVmaze fallback body cap is the next source guard to verify. Linux native Wayland and GNOME GStreamer security remain NOT READY; Windows acceptance remains separate.

Metadata JSON reads for the main catalog and the TVmaze fallback are bounded at 4 MiB before parsing. Red/green loopback regression and 19 target tests verified. Reviewed adjacent provider readers; IMDb suggestions and posters already have independent caps. No Flatpak rebuild for this source checkpoint, no live provider calls. Linux remains NOT READY for the existing runtime and native Wayland gates.

Consolidated a282a3f Flatpak includes the latest response bounds. Full offline Rust/JS, SHA and KDE XWayland entry-point smoke passed. README documents XWayland as the 1.0.2 compatibility launch; known native Wayland frame ordering moved to the next release by owner decision. Linux remains NOT READY because the published GNOME 50 runtime commit is unchanged and the GStreamer release gate remains. Windows follow-up is separate.

- Verified archive SHA and the handoff manifest, fetched local bundle into refs/handoff/linux-9a7a3df and fast-forwarded the clean Windows checkout. Added Windows poster and restore checks plus localized NSIS pages and artwork. Kept Windows upgrades bound to the registered folder after review. Windows Cargo uses a new locked registry cache on Z: because the inherited vendor does not contain rusqlite 0.41.1.

- Current Windows NSIS built and SHA verified. Preserved isolated playback and guest evidence. New Sandbox session started and connected through official CLI to continue upgrade and comparison.

- Silent NSIS lifecycle passed in a fresh Sandbox. No host install performed. Overall NOT READY pending the interactive RU/EN and DPI/cancel acceptance, live seek/audio/restart/close, privileged ETL and Linux runtime gate.

- Windows seek/audio/resume/close acceptance passed on the current NSIS binary with the owned two-track fixture. Installer interactive acceptance, FileIO and Linux GStreamer gate remain open.

- Fixed confirmed NSIS source encoding mismatch and built a separately hashed installer in ../rc-102-utf8-artifacts. Preserved previous artifact.

- Prepared evergreen RU/EN README locally. Proposed GitHub About for separate publication: Local-first media library and player for Windows and Linux, built with Rust and Dioxus. Embedded FX-Torrent with RAM-bounded streaming, FFmpeg HLS, ArtPlayer, SQLite, metadata search and a LAN remote. Public metadata was not changed.

- Current AppImage QA artifact and provenance are in ../rc-102-current-linux-artifacts. Verified Arch host option and Ubuntu candidate metadata without changing installed packages. Overall NOT READY.

- Current AppImage passed isolated Xvfb startup in Ubuntu WSL. Physical XWayland QA and the separate GStreamer runtime gate are unchanged.

- Final NSIS RU/EN full-width Components and pre-install cancel observed in Sandbox. Scoped Windows playback storage review completed; system drive FileIO remains unverified. Overall release NOT READY pending remaining FileIO/DPI and Linux runtime gate.

- Added fail-closed combined release checks. Require reviewed GStreamer provenance plus Windows and AppImage acceptance before filling packaging/flatpak/release-runtime.json. Latest public assets and release scope unchanged.

- Added source-tree binding for release acceptance and a compact CachyOS AppImage acceptance guide. No Linux session or system update started.

- Completed scoped local secrets audit and sanitized the WebKit QA trace finding. Retained only redacted audit reports and recorded third-party binary findings separately. No history rewrite or publication.

- Classified WebKit handshake metadata and two FFmpeg PEM markers. The third FFmpeg string remains unresolved. Added a checksum-pinned redacted Git history gate to release CI.

Imported the Windows QA handoff on Btrfs and verified current AppImage playback in private Xvfb. The extracted FFmpeg in NSIS matches the upstream ffmpeg-static release byte for byte. Meaning of the redacted match remains open. GNOME 50 runtime unchanged. See CACHYOS_ACCEPTANCE.md for the physical KDE run.

Follow-up AppRun smoke confirmed host GStreamer and videoparsersbad mapped during owned playback, then normal exit on WM_DELETE_WINDOW with intact SQLite. Added a checksum-specific AppRun fallback to the morning acceptance instructions. Physical KDE acceptance and the Flatpak runtime gate remain open.

Verified playback history restoration in isolated AppRun: resumed at saved 4 seconds, then exited normally and saved 8/18 seconds. Morning KDE acceptance and the Flatpak runtime gate remain open.

Current AppImage HTTP Range/206 passed at start, midpoint and end of the owned fixture; no buffer code changed.

Verified private Xvfb pointer seek in both directions, track 2 selection and fullscreen enter/exit requests on the current AppImage. Physical KDE and audible playback remain unverified.

Current AppImage 600-card private Xvfb scroll passed with frame p95 22 ms and matching profile data. Physical KDE and patched Flatpak runtime remain outstanding.

- Ran the minimal offline buffer-accounting check from HEAD `e3265d3` using existing sibling `../target` and pre-populated `../cargo-sec-advisory`: `RUSTUP_HOME="$PWD/../rustup" CARGO_HOME="$PWD/../cargo-sec-advisory" CARGO_TARGET_DIR="$PWD/../target" PATH="$PWD/../rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH" cargo test --locked --offline --manifest-path desktop-rust/Cargo.toml --lib ram_budget::tests`. Result: test profile finished in 0.23s; all four `ram_budget` tests passed (`4 passed; 0 failed; 0 ignored; 99 filtered out`). Reviewed related FX 1536 MiB ledger assertions; the ignored large owned-fixture test was not rerun. This verifies ledger unit behavior only, not actual process memory or saturation. Remaining manual KDE/Flatpak/runtime/FFmpeg gates stay open.

Confirmed the terminal result of the existing large owned-fixture FX-Torrent run; no duplicate test was started. Follow-up FFmpeg extraction did not reproduce the original scanner's marker ordinals, so the redacted match remains unresolved. GNOME 50 is unchanged. The physical KDE XWayland acceptance still requires the owner.

Visible KDE XWayland playback and normal close passed through extracted AppRun. Physical observations and player control acceptance remain open.

Owner reported no visible frame jumps in the physical KDE XWayland AppRun session. Scoped shutdown succeeded. Remaining player controls and sound were not confirmed in KDE; Flatpak GStreamer fixes remain unverified.

Audio remains unconfirmed at the physical output. QA received a nonzero signal on IEC958 and shut down before the Windows reboot.

- Revalidated the Windows-to-Linux QA handoff at `04f3191`: all 11 listed SHA-256 entries passed and Git verified the bundled branch and full history. The owner reported 432 seconds without frame spikes on physical KDE XWayland at Linux `ec6bb77`. Native Wayland remains deferred. Linux `8d42523` (audio follow-up) was not imported; neither Linux commit resolves in this Windows repository.

- Evaluated Gyan FFmpeg 9.1 as a Windows replacement and built a separate NSIS QA candidate in `../ffmpeg-91-qa`. The current release pin remains under review while corresponding-source coverage and end-to-end app acceptance are pending. The previous packages and release approvals were preserved.

- Ran the application extracted from the FFmpeg 9.1 QA NSIS in a fresh synthetic profile with onboarding preset and a migration marker. ArtPlayer seek, second audio, normal exit and restart/resume passed. Both runs observed the process image at the checksum-verified packaged FFmpeg path. The current release pin remains pending corresponding-source coverage.

- Passed the FFmpeg 9.1 QA NSIS silent upgrade in disposable Windows Sandbox. Verified both installers inside the guest, installed 1.0.1, upgraded to 1.0.2, verified the installed app and FFmpeg hashes, uninstalled, and confirmed the preserved synthetic SQLite and settings are byte-identical.

- Cross-built Windows x64 FFmpeg 9.1 in Ubuntu WSL with the upstream signed tarball, pinned x264 and NVENC headers and a user-local, version-pinned MinGW toolchain. Packaged a new QA installer, verified the extracted payload and passed actual ArtPlayer playback/restart. Previous FFmpeg 9.1 QA NSIS clean install and uninstall passed in a separate Sandbox. See TEST_REPORT.md for scope and remaining checks.

- Fixed the NVENC probe minimum frame error with one 640×360 synthetic frame, preserving the existing five-second timeout and UHD encoding settings. The RTX 4060 accepted this probe, encoded 4K HLS, and the same app fell back to libx264 at 4K after an injected hardware-segment failure. Added a Windows CI cross-build of the pinned FFmpeg sources and paired source archive.

- Verified the final NVENC QA NSIS in Sandbox and reran the checked-in FFmpeg recipe locally. The recipe reproduced the tested FFmpeg executable byte for byte. Release approval remains empty; no package was published.

- Rechecked the release inputs at a08c556. The current QA NSIS, AppImage and Flatpak match their recorded digests. The Linux KDE audio commit 8d42523 is absent from this repository and no matching bundle was found in the Windows handoff locations checked. A final AppImage build is deferred until that commit can be verified and integrated.

- Prepared a disposable Windows Sandbox for alternate DPI. Verified the exact NVENC QA NSIS hash on the host and confirmed the candidate is mapped read-only inside the active guest. Guest scale and RU/EN rendering still require observation.

- Stable release scope approved by the owner: Windows NSIS, AppImage, SHA256SUMS and third-party notices. The stable workflow downloads the two exact artifact groups and rejects a Flatpak group even when validly stamped. Separate manual Flatpak QA builds carry a QA filename, provenance and the runtime warning. Approval fields remain unset.

- Owner accepted live Windows 1.0.2 playback. Forward and backward seek worked with noticeable buffering that the owner considered noncritical. No measured seek latency is available. The owner reported smooth playback and synchronized audio. Keep seek latency as a follow-up.

- Linux stable AppImage from Actions 52738640809 (`1687d0d`) passed physical XWayland playback on CachyOS: owner confirmed audio on AD107 and smooth video; actual backward seek, normal exit and isolated SQLite integrity succeeded. Flatpak QA from separate successful Actions 52739779667 (`8895201`) was built and verified; runtime advisories remain open. Windows-only retry 52742548613 fixes the CI NSIS script path. Release after verifying the exact selected receipts; no unverified artifact promoted.

### Desktop search performance (31 December 2026)

- Separate local branch from d6502e3; Android, application data, FX-Torrent and playback settings untouched. Qwen3-Coder-30B-A3B/OpenCode reviewed the search path in short batches. Its general grouping idea was checked against the source; suggestions to drop intermediate pruning or add supposedly missing validation were rejected because they would change existing behavior or duplicate existing validation.
- Cached local index title variants are now processed in one streaming DEFLATE/JSON pass, independently retaining the same top 60 and stable order per title. Existing source selection, year/hash filters, validation, size bounds and serial fallback for missing/corrupt caches are preserved. Network providers and initial cache download are unchanged.
- Windows debug synthetic benchmark (30,000 records, five alternating paired runs per case): two variants 813 -> 443 ms (1.84x), three variants 1288 -> 510 ms (2.53x). Exact grouped result equality checked on every run. Production network and UI end-to-end times were not measured.

### 31 December 2026 — cloud search and tunnel resilience (desktop)

- Imported the verified first-pass alias optimization from the Windows worktree into a dedicated cloud branch. Added a bounded RAM-only warm-query cache, single-flight cold index download with validated atomic publication, and partial-result retention for interrupted Torrents.csv pagination.
- Fetch Torznab capabilities once per endpoint/key within a five-minute window; parallelize up to three aliases, retain successful aliases, limit network waits, and keep credential-bearing requests from following redirects. Only loopback endpoints bypass HTTP proxying; all external connections retain system routing/VPN.
- Start metadata lookup alongside the primary source; skip a redundant Cinemeta/Wikidata retry before TVmaze fallback. Resolve DHT bootstrap names concurrently via the system resolver with bounded per-name waits.
- Headless Rust and JS checks passed. Full desktop build/test remains pending GUI system dependencies and a real TUN VPN run; no published release or Android changes.

### 31 December 2026 — cloud FX-Torrent reconnect and Linux build

- Rehydrated and verified the previous two-commit patch after the disposable cloud reset; reconstructed tree matched the prior checkpoint.
- Prevented tracker failures from permanently blacklisting a recovered endpoint. Automatic announces now publish fresh peers; independent discovery continues when a tracker is unavailable. Initial HTTP tracker setup no longer sends speculative HEAD; UDP tracker session renewal and late-response rejection tested.
- Installed the necessary Debian development packages into a private workspace sysroot (no system/user PC changes); the real Dioxus desktop binary builds on Linux. A desktop window cannot be opened in this cloud because Unix socket creation is forbidden, including in an isolated Xvfb. Actual TUN remains unverified.
