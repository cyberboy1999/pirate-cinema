# Pipeline hardening — 2027-01-01

Follow-up to stable v1.0.3; its tag, assets and main remain untouched. Candidate work lives in `next/pipeline-hardening-20270101`. This is not a new release.

## P0 implemented locally

- Publisher creates or resumes a matching draft, checks exact commit/tag, title, notes, all remote asset sizes/digests, and only then marks Latest. Wrong tags, partial public releases, unexpected assets, failed uploads and mismatched draft metadata fail closed; no force and no clobber. Public BUILD_INFO includes only structured source/run/runtime/tree/job checks and verified artifact evidence, not free-form acceptance notes.
- Existing Windows job installs the exact signed-by-provenance NSIS artifact only on a fresh GitHub-hosted runner, verifies install path/version, runs synthetic H.264/AAC generation and seek/decode with the installed FFmpeg, starts the actual application with an isolated profile, checks window/history startup and closes normally. It does not claim GUI media playback.
- Existing Arch job still performs the previous native build/smoke; its packaged AppImage test now verifies provenance, tests host FFmpeg on owned synthetic media, checks the exact AppImage window and SQLite profile, and requests normal shutdown through a disposable X11 window manager.
- Existing Flatpak job installs the exact built bundle and runs packaged GStreamer verification and HLS smoke in the installed application, confirming the same runtime commit. This does not claim interactive GUI playback.
- NSIS checks the installed VC++ version against the bundled version before changing application files, skips equal/newer runtime, handles success/reboot-needed exit codes, and aborts on an actual failure. The extracted v1.0.3 VC payload was confirmed as 14.44.35211.0 and matches its pinned SHA-256.

## Verified locally

- 8 publisher tests and 3 acceptance/asset tests pass (all publication calls mocked, no real tag/release created).
- PowerShell script parses and refuses a local-host run; Git Bash syntax check and CI guard for the AppImage script pass (no WSL).
- Actionlint 1.7.12 validated the full workflow; NSIS localization preprocessor and compilation of an isolated fixture installer passed. Installed-run behavior still requires the CI/Sandbox check.
- Exact published v1.0.3 NSIS artifact was extracted, not installed, and its embedded FFmpeg created and decoded a synthetic H.264/AAC file after seek. No user profile was touched.

## Remaining acceptance gates

Full three-platform CI must exercise the new smoke scripts before merging. Do not publish this candidate. Real GUI playback/seek/position preservation and Windows update-profile testing remain to be implemented/verified. TUN and native Wayland remain separate real-device checks. After P0 is proven, P1: version-pinned FFmpeg/Rust/AppImage runtime, cache invalidation and measured cold/warm runs; remove redundant Arch native rebuild only after its replacement is qualified. Download Center is outside the release workflow and needs no regeneration per release.

## Candidate CI #97: diagnostic follow-up

Run 53026000554 failed only the new normal-close gates on Windows and Arch: the actual package launched and reached the prior window/database checks, then did not exit within 20 seconds. Flatpak passed. Do not treat either timeout as a passing package. The stable application's Rust sources are identical to the initial test candidate; the cause remains unconfirmed.

Reproduction constraints: the exact stable AppImage SHA-256 verified in a disposable Debian cloud lab. Xvfb, DBus, Openbox and libraries were obtained and unpacked without system installation; both DBus and X11 local socket creation are denied by the cloud runtime, so no successful desktop reproduction is claimed. Two isolated Windows Sandbox attempts did not reach a verified app window and were stopped. The user's installed application and personal profile were not altered.

The next candidate keeps the existing 20-second normal-close timeout, waits for an opt-in round trip from an actual rendered `.app-shell`, and records static lifecycle markers through the native close hook, playback flush, owned-process shutdown and close enqueue. Missing markers fail closed; this is a targeted diagnostic and a stronger startup gate, not a proven shutdown fix. The marker file is precreated in the disposable profile; no user content or credentials are recorded. Review the exact candidate logs before changing production shutdown logic.

## Candidate CI #98: exact packaged lifecycle succeeded

Run 53038075669 at fb65e038190b6ec147d6e140ab194fdf58ba4e33 completed successfully: quality, windows-ffmpeg, Windows exact installer, Linux AppImage, Arch packaged smoke, and Flatpak. Publish-accepted was intentionally skipped. The previous close timeout did not recur after waiting for actual UI readiness; this qualifies the stronger lifecycle test, not a production shutdown fix or GUI playback pass.

Next isolated playback gate: reuse the existing loopback-only owned BitTorrent seeder from the QA lab; generate a sufficiently long synthetic H.264/AAC fixture with the installed FFmpeg, seed a disposable profile only, drive the existing Library / single file Play flows, require a real HTMLVideoElement advancing and a completed backward seek (not a timer), then close normally and inspect the SQLite media_file_history saved position. Resume must be verified by reopening the same isolated profile. Gate each platform using the exact accepted package; keep old lifecycle tests and Flatpak HLS smoke. Use an opt-in fixed trace (no content/credentials) where actual WebView state requires native instrumentation. No production behavior change or stable tag movement.

### 03:35 EKB — actual owned-media GUI gate (candidate)
- Added fixed opt-in WebView smoke script guarded by GitHub-hosted CI, actual library click/play, decoded frame progression, backward seek, progression after seek, pause, clean close, second launch using Resume.
- Windows NSIS and Arch AppImage exact-package scripts use a 40s synthetic H.264/AAC MP4, isolated private localhost torrent seeder, no personal profiles or public torrents. SQLite independently verifies saved position/duration and launch count. Flatpak retains its existing installed GStreamer HLS gate, not yet full GUI playback.
- Local lightweight checks: cargo fmt, Node JS syntax, PowerShell and Bash syntax, diff check and loopback seeder/tracker/handshake/piece/SQLite test PASS. Full packaged GUI correctness awaits hosted runner (no local heavy build); stable remains unchanged.

### 05:30 EKB — exact owned playback smoke diagnosis

- Run 53051964259 (e9d21e5): Windows exact-package initial playback, advancing decoded frames, backward seek, continuation, pause and all close lifecycle markers passed. The history validator queried `file_index=0`; FX catalog assigns `VideoFile.id = index + 1` and history stores that ID. Verify exact hash, ID 1 and filename `owned-fixture.mp4`, retaining duration/timecode/launch checks. A separate unit test rejects rows with wrong index, name or hash.
- Arch job opened the exact library card but produced no play-click marker or tracker requests before timeout. Cause remains unconfirmed. The test now waits for the exact synthetic file row, checks its own Play/Resume control and emits fixed diagnostic markers for missing/filtered/unavailable rows, disabled/mismatched buttons and visible app errors. The isolated hosted test also traces metadata lookup requested/resolved/failed; no user content or normal runtime behavior change.
- Cloud exact checkout: Python fixture tests 2/2 (including loopback tracker and exact history validator), JavaScript syntax and Git diff check pass. No local Rust compiler or GUI run; no new CI yet. Push/dispatch only after access to the authorized Windows checkout returns.

### 15:43 EKB - navigation race isolated in package smoke

Run 53124070617 (c37ef13) passed Windows actual initial playback, backwards seek, close, persisted history, second launch Resume and pause. Linux build and Flatpak passed their existing checks; Arch packaged test stopped at `diag_detail_missing` after the synthetic click marker, with no Rust `fixture_metadata_requested`.

Source investigation: Home renders the same MediaCard in its "New in the library" shelf. The smoke previously clicked the Library nav, immediately accepted any global matching card, and clicked it before a delayed WebView page transition finished. A deterministic test with delayed navigation reproduces the stale home-card click; it also reproduces incorrectly clicking Home if the Library page never activates. Both tests fail on the original code. This is a confirmed test race; its role in the actual Arch CI failure remains to be verified by a new packaged run.

The smoke now waits for the active Library nav and actual Library screen, locates the fixture only inside that screen, and waits for rendered detail before querying the file row. Static phase markers distinguish navigation failure from file metadata failure. No production UI or streaming changes, no weakened playback/history assertions.

### 16:40 EKB — both exact GUI package gates passed

Run 53127760481 (`9d58095`) is green. Arch and Windows both decoded owned fixture video, advanced frames, completed backward seek and resumed, paused, closed normally, and reopened the same profile at the saved position. Flatpak was only qualified for installed GStreamer/HLS, not GUI playback. No publish job ran.

### Next P0 candidate — installed Flatpak GUI and Windows upgrade profile

- Share the proven exact AppImage playback driver with the installed Flatpak, validating package provenance and runtime, starting its actual default command under Xvfb/DBus/Openbox. Explicit CI variables and a unique directory in the Flatpak's own permitted app data (`~/.var/app/<id>/data`) are sufficient; no broad host filesystem grants, alternate app command, production instrumentation changes or new UI permissions. Keep the existing installed GStreamer/HLS smoke; demand actual decoded frames, seek, pause, independent SQLite resume state and clean close for both packages.
- Windows now fetches published stable v1.0.3 installer (exact size 56,441,715 bytes; GitHub SHA-256 `3e0b89f1abb544817960ffc6ab7cb7870386e8b072589a8e421423850cb7fba5`), installs it to a new disposable non-default location, starts stable to initialize the genuine `portable-data` schema, and closes it. Seed deterministic historical state at 6 seconds and a favorite for the owned fixture in that initialized database; this is synthetic prior history, not purported real playback by the stable app. Upgrade with no `/D` override so the new installer must honor the previous registry location, and require a changed installed binary plus exact pre-upgrade history, settings, library and cached metadata. Verify actual candidate GUI Resume and persisted playback with the old first-played marker and favorite intact. The fresh-profile decode/backward-seek/restart gate remains separate afterward. Current Cargo version still 1.0.3; this tests upgrade/reinstall to a distinct candidate binary, not a version-number bump.
- Exact stable tag source `4e3879e90c2404b90eed132ffdba1a466fa3504b` confirms portable profile fallback, all sentinel settings and history/collection columns. Unit tests reject missing or changed history, collection, metadata, settings, uninitialized data and unpersisted Resume. A fake-app orchestration test runs the Linux shell entrypoint for both package types, checks the real fixture seeder setup and correct command/environment dispatch, and fails closed on a non-hosted invocation. These are command-path tests, not GUI playback evidence.
- Cloud checks: PowerShell 7.5.4 syntax parser, actionlint 1.7.12, Bash syntax, existing loopback/SQLite fixture tests, new upgrade-state and Linux mock-orchestration tests, existing JS navigation race tests, and Git diff check. The cloud runtime cannot launch the native graphical Flatpak sandbox or Windows installer; only the next authorized hosted CI can qualify these two new end-to-end gates. No push, no new run, no publication and no production application code changed.

### Metadata refresh: avoid repeating the same bilingual lookup

`metadata_queries` concatenates the saved title's original/localized alternatives with those from the release. The previous `Vec::dedup_by` only removed adjacent equal strings; for saved `Сёгун / Shogun` and release `СЁГУН / shogun.2024.S01.1080p`, the actual ordering was `[Shogun, Сёгун, shogun, СЁГУН]`, so a failed provider lookup could repeat both network requests. Filter on the Unicode lowercase key before collecting, preserving the first occurrence and the provider priority. Add regression cases for nonadjacent repeats, case variants and retaining a distinct later title. A Rust build/test is still required: the cloud executor has no Rust toolchain installed. This change is separate from the package gate commit.
