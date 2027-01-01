# Windows in-place upgrade gate — 2027-01-01

## Exact failure and root cause

Hosted CI run 53134793311 Windows job 164544478604 reached native GUI actual Resume, resume_verified, playback_paused and close_enqueued, then failed at smoke_upgrade_profile.py:41: history identity, first-played or watched flag changed. The other installed Linux/Flatpak checks passed in that run, according to the CI report. This commit corrects the verifier, not the production playback behavior.

The published v1.0.3 tag and the candidate have the identical HistoryStore::mark_played SQL: both inserting a launch and updating an existing file set is_watched=1. The GUI launch_playback obtains the saved offset first, prepares the stream, and calls mark_played after successful preparation. save_progress updates progress and last-played only. This is intentionally the launch-based viewed-marker behavior, not an end-of-media threshold, as explicitly asserted by the pre-existing tracks_file_launch_and_position_independently_of_viewed_marker test. A previously manually cleared flag remains cleared through installation; when actual Resume launches, the stable contract marks the item viewed.

The gate previously demanded is_watched=0 both before and after the successful launch. Now it demands exactly 0 before launch and exactly 1 after it, while preserving all identity, first-played, settings, library, metadata digest and favorite assertions. It also checks the exact synthetic file path and changed last-played after Resume, retaining the existing progress/duration/launch-count bounds. Failure messages identify mismatched fields without emitting timestamps, paths or names, using boolean equality and synthetic numeric expected/actual fields.

## Reproduction and verification

- Native actual HistoryStore on the existing Rust SDK: 10/10 history tests passed, including new exact pre-upgrade fixture row in real schema, reopen, mark_played, save_progress, reopen and assert identity, timestamps, viewed marker, launch count and progress.
- Independent disposable cross-language reproduction: actual Rust HistoryStore initialized a SQLite database; the actual Python upgrade verifier prepared and verified installed state at 6 seconds; real Rust mark_played and save_progress stored the synthetic Resume. The old verifier then failed with the exact CI assertion. Read-only SQL showed the row ('owned-fixture.mp4', 'owned-fixture.mp4', '2026-12-31T12:00:00Z', 8, 40, 1, 2), in order name, path, first played, position, duration, watched, launches. The corrected verifier accepted the same database and returned 8 seconds.
- Python verifier tests: 5/5 passed, including rejection of watched changes before install, missing viewed transition after Resume, and corrupt first-played, path, missing progress or launch count; pre-existing settings, metadata and favorite loss checks retained.
- Native no-default-features clippy all lib tests with warnings denied, cargo fmt, git diff --check passed.
- Native Windows exact installer/GUI gate must rerun in hosted CI. This is not a new successful Windows build or a fresh GUI playback claim. No production semantics, installer, stable release, Android or Download Center changed.
