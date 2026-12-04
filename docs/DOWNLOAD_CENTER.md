# Download Center / Центр загрузок

## Scope / Назначение

The generated block at the top of README unifies Desktop and Android downloads.
Application UI, native code and build jobs are unchanged. Only the two obsolete
Android-prototype paragraphs outside the block were clarified.

SVG-панели используют графитовую палитру и точный акцент Desktop, а не
предполагаемый медный оттенок: `#f5c451` (тёплый золотистый).

| Token | Value | Evidence |
| --- | --- | --- |
| Background | `#08090c` | `desktop-rust/assets/app.css`, `:root --bg` |
| Surface | `#12151b` | `--surface` |
| Elevated surface | `#20242d` | `--surface-active` |
| Primary text | `#f5f2ea` | `--text` |
| Secondary text | `#a2a3a8` | `--muted` |
| Primary accent | `#f5c451` | `--accent` |

The Android application's mint `#62dfa1` remains unchanged. This README follows
the Desktop visual authority. The ship silhouette is vectorized from the existing
`public/pirate-cinema-logo.png`; its inherited third-party lettering is excluded.
No additional pirate imagery or film posters are introduced. System fonts keep
SVG self-contained; no webfont, script or external image request is needed.

## Generation / Генерация

```sh
python scripts/generate_download_center.py
python scripts/generate_download_center.py --offline
python -m unittest discover -s tests -p test_download_center.py -v
```

Python's standard library independently queries `/releases/latest` for each
repository. Drafts, prereleases, nightly/snapshot builds and service artifacts
are excluded. A nightly marked as latest falls back to paginated release lists.
Release assets are always paginated and deduplicated. Versions, publication dates,
asset names, sizes, architectures, build types, download counts and direct URLs
come from the API; no version-specific values occur in generator code.

Architecture is inferred conservatively from names. `arm32-arm64` is labeled
`ARM64 + ARMv7`, not universal (the APK does not contain every ABI). Unknown
architectures are explicitly unspecified. Archives are not called portable unless
their name says so; AppImage is portable. AAB and service archives are not offered
as directly installable applications. New unsupported naming conventions require
a classifier update, rather than a guessed platform.

`assets/readme/release-data.json` stores last-known metadata per edition. Network,
rate-limit, malformed or truncated HTTP-response failures retain that edition's
previous metadata, while the other edition can update. A successful latest-release
404 means no stable release exists. The page then links to all releases without
offering prereleases as stable. Missing initial data is labeled unavailable.
No fetch timestamp is serialized: identical API data produces identical bytes.

Download counts remain in the cached API metadata but are not displayed: the
statistics banner was removed at the owner's request. Stars, license metrics
and all-time downloads are also omitted.

The generator escapes API text as XML/Markdown, restricts direct links to the
corresponding GitHub repository, validates marker counts, uses atomic file writes
and an exclusive writer lock. It deletes only `download/{edition}/generated-*.svg`
files which it owns. A crash may leave `.download-center.lock`; remove it only
after confirming no generator is running. CI uses a fresh checkout each run.

## Automation / Автоматизация

`.github/workflows/update-download-center.yml` runs:

- on published, edited, deleted or unpublished Desktop releases;
- after a successful `Build Pirate Cinema release` workflow, including uploads
  created with `GITHUB_TOKEN` (which do not emit another ordinary release run);
- manually through `workflow_dispatch`;
- at minutes 17 and 47 each hour (GitHub scheduling may be delayed);
- optionally through `repository_dispatch: android-release-updated`.

Pull requests run tests with read-only permissions. Publishing has `contents:write`
only in its own job, checks out the default branch and commits only generated
outputs when changed. Workflow concurrency serializes publishers; no push event
is subscribed to, so bot commits cannot create a loop. A concurrent human edit
that prevents fast-forward fails safely; rerun the workflow rather than force-push.
Branch protection is never weakened. If direct bot pushes are prohibited, route
the generated commit through the repository's existing PR approval process.

Normal periodic polling needs only the supplied `GITHUB_TOKEN`. Android changes
are detected within the next scheduled run without additional credentials. For
optional immediate dispatch, configure a separate GitHub App/fine-grained token
limited to this Desktop repository's Contents write permission in the Android
release workflow, then send `POST /repos/cyberboy1999/pirate-cinema/dispatches`
with `{"event_type":"android-release-updated"}` after assets finish uploading.
This optional credential is not installed or required by this change.

## Verification / Проверки

- 16 unit/integration tests cover independent and simultaneous edition changes,
  API/network/rate-limit/truncated-response failures, no stable or prerelease-only
  repositories, nightly fallback, asset pagination/deduplication, added/deleted/
  renamed assets, architecture/size/card-count changes, XML/HTML escaping,
  foreign URL rejection, 35-build layout input, marker safety, repeat-run byte and
  mtime identity, stale generated-file cleanup, exclusive-writer contention and
  two concurrently launched generator processes.
- Workflow parsed and checked with actionlint 1.7.12. The downloaded development
  tool was verified against its published SHA256; it is not committed.
- Required source regression checks: Cargo formatting passed; offline locked core
  library tests without Desktop features passed 57 tests (3 external-service tests
  intentionally ignored); all 7 JavaScript controller test files passed. No Desktop
  application binary or Android APK was built for this documentation change.
- Actual GitHub Markdown API confirms `<picture>` and linked SVG cards survive
  rendering. Actual HEAD requests for all three stable installation URLs returned
  HTTP 200 with matching content lengths at implementation time.
- Every SVG was rasterized with Chromium. Desktop light/dark (1000px), tablet
  light (768px) and mobile dark (390px) were inspected. The compact revision was
  checked again at 1000px (light/dark) and 390px (dark). Download cards are 260px
  wide in a single shared row on desktop, wrapping on mobile. The first banner is
  split into adjacent 38% / 30% / 32% SVG fragments, using the inline-image approach
  from [imagetest](https://github.com/sadCTNBEH/imagetest). The first two fragments
  are independently linked to Desktop and Android stable releases. Mobile sources
  use the same proportions and larger type. Browser hit tests at 1000px and 390px
  confirmed both version regions resolve to the correct link, without seams or
  wrapping. No separate version buttons or statistics banner remain below it.
- Native GitHub iOS/Android app rendering, real release deletion/edit events and
  optional cross-repository dispatch were not physically exercised. Event behavior
  is configured and fixture tested; no fake releases were published for testing.

Generated previews and development tools are under ignored `local-builds/`.
The [first real manual run](https://github.com/cyberboy1999/pirate-cinema/actions/runs/47337618087)
completed successfully on the default branch: all 15 tests passed, both release
sources refreshed, and the unchanged result correctly created no commit. The
[pull-request test run](https://github.com/cyberboy1999/pirate-cinema/actions/runs/47337496721)
also passed. The source change was merged through
[PR #10](https://github.com/cyberboy1999/pirate-cinema/pull/10).
No Desktop or Android application build is needed for this change.

## Files / Файлы

- `assets/readme/theme.json`: source palette.
- `assets/readme/icons/brand.svg`: existing ship mark as vector paths.
- `assets/readme/banner*.svg`: complete source panels and independently linked responsive fragments.
- `assets/readme/download/{desktop,android}/generated-*.svg`: generated cards.
- `assets/readme/release-data.json`: last-known independent release metadata.
- `scripts/generate_download_center.py`: stdlib API and rendering pipeline.
- `tests/test_download_center.py`: deterministic and failure-path tests.
- `.github/workflows/update-download-center.yml`: update and PR verification.
- `README.md`: delimited generated block and two Android-link clarifications.
- `.gitignore`: Python bytecode and generator lock exclusions.
