# Download Center / Центр загрузок

## Scope / Назначение

The generated block at the top of README unifies Desktop and Android downloads.
Application UI, native code and build jobs are unchanged. Only the two obsolete
Android-prototype paragraphs outside the block were clarified.

SVG-панели используют графитовую палитру и точный акцент Desktop, а не
предполагаемый медный оттенок: `#d2aa84` (тёплый золотистый).

| Token | Value | Evidence |
| --- | --- | --- |
| Background | `#101319` | `desktop-rust/assets/app.css`, `:root --bg` |
| Surface | `#191d24` | `--surface` |
| Elevated surface | `#292d35` | `--surface-active` |
| Primary text | `#ebe7e0` | `--text` |
| Secondary text | `#b7b4b1` | `--muted` |
| Primary accent | `#d2aa84` | `--accent` |

The Android application's mint `#62dfa1` remains unchanged. This README follows
the Desktop visual authority. The ship silhouette is vectorized from the existing
`public/pirate-cinema-logo.png`; its inherited third-party lettering is excluded.
No additional pirate imagery or film posters are introduced. System fonts keep
SVG self-contained; no webfont, script or external image request is needed.

## Permanent latest links

The four cards link to the current stable release page of the corresponding repository:
Windows EXE, Linux AppImage, Linux Flatpak, and Android APK. GitHub resolves
`/releases/latest` dynamically. The user chooses the versioned file in Assets.
Version numbers, file sizes and dates are deliberately absent from the artwork, so
subsequent releases require no README update. Desktop and Android remain independent.

## Design changes only

```sh
python scripts/generate_download_center.py
python -m unittest discover -s tests -p test_download_center.py -v
```

The generator is offline and deterministic; it only regenerates artwork and the
marked README block, preserving unrelated README content. It uses atomic writes
and a writer lock. The optional GitHub workflow has only `workflow_dispatch`,
and is disabled unless the owner explicitly requests a design refresh. No
release workflow, cron, repository dispatch or automatic network polling updates
this center. No application build or special credentials are necessary.
