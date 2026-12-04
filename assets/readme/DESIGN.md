---
name: Pirate Cinema README Download Center
description: Self-contained graphite SVG release tiles inheriting the Desktop palette.
colors:
  accent: "#f5c451"
  background: "#08090c"
  surface: "#12151b"
  elevated: "#20242d"
  text: "#f5f2ea"
  muted: "#a2a3a8"
typography:
  display:
    fontFamily: "Segoe UI, Helvetica, Arial, sans-serif"
    fontSize: "64px"
    fontWeight: 650
  title:
    fontFamily: "Segoe UI, Helvetica, Arial, sans-serif"
    fontSize: "30px"
    fontWeight: 650
  body:
    fontFamily: "Segoe UI, Helvetica, Arial, sans-serif"
    fontSize: "18px"
    fontWeight: 400
  label:
    fontFamily: "Segoe UI, Helvetica, Arial, sans-serif"
    fontSize: "17px"
    fontWeight: 400
rounded:
  tile: "28px"
  action: "14px"
spacing:
  card-inset: "36px"
  banner-inset: "40px"
  statistics-inset: "30px"
components:
  download-tile:
    textColor: "{colors.text}"
    rounded: "{rounded.tile}"
    width: "560px"
    height: "288px"
  download-action:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.background}"
    rounded: "{rounded.action}"
    width: "206px"
    height: "52px"
---

# Design System: Pirate Cinema README Download Center

## Overview

**Creative North Star: "Private screening room"**

This system covers only `assets/readme/` and its generated GitHub README block. Graphite tiles, quiet tonal depth and warm gold carry the Desktop cinema identity into a self-contained download surface. It does not redefine either application's UI.

**Key Characteristics:**
- Graphite tvOS-style tiles with restrained gold actions.
- Existing ship silhouette and self-contained system typography.
- Equal Desktop and Android treatment with independent release metadata.

## Colors

### Primary

Warm gold identifies downloads, release labels and the existing ship mark. The exact Desktop accent is authoritative; it is not copper.

### Neutral

Background, surface and elevated graphite establish the dark material family. Warm near-white carries primary information; muted gray carries secondary metadata. `theme.json` records the palette inherited from `desktop-rust/assets/app.css`; the surface token also supplies icon cutouts.

**The Inherited Palette Rule.** Keep README colors tied to the verified Desktop tokens; do not infer replacements from brand imagery.

## Typography

All SVG text uses the frontmatter system stack, as required by the self-contained artifact brief. This is a scoped portability decision, not an application-wide display-font prescription.

Display is 64px on the wide banner and 43px on mobile. Card platform titles use 30px/650; architecture uses 25px/600. Supporting banner text uses 30/23px and 22/18px desktop/mobile. Metadata uses 16–20px, generally weight 400; the action label is 19px/650. SVG coordinates position baselines; no line-height or letter-spacing scale is established. Sizes are SVG user units before README image scaling.

## Layout

Wide/mobile banners are 1200×330 and 600×390. Statistics are 780×248 and 420×248. GitHub `<picture>` switches these at max-width 600px. Download tiles retain a 560×288 viewBox and are linked at width 360 in normal Markdown flow; wrapping belongs to the host renderer. Banner, card and statistics insets follow the frontmatter. Editions share the same card template and heading level.

**The Edition Parity Rule.** Desktop and Android use the same visual hierarchy; versions remain independent.

## Elevation & Depth

No drop shadows or motion are built. Each tile uses an elevated-to-background linear gradient, an upper-right gold radial wash fading from opacity .12 to zero, and a thin white gradient edge with .22/.04/.10 opacities. These are native SVG materials, not interactive elevation states.

## Shapes

Tiles use softly rounded outer corners; the inset download action uses the smaller radius. Platform symbols and the existing ship silhouette are vector paths, not font glyphs. The ship excludes inherited lettering.

## Components

### Banner

A calm brand panel with the ship, product name, short proposition and independently generated edition labels. Mobile moves edition labels into separate rows.

### Download tile

Platform symbol and title lead; architecture, package type, size and release tag support the gold action. The whole image is a Markdown link to the actual stable release asset. The painted action is part of that image, not a separate HTML control. No custom hover, focus or pressed states exist; the host owns link behavior. Alternative text carries the download details.

### Statistics panel

Two equally weighted edition rows show publication date, installable-build downloads and architectures. Mobile uses shorter lines. Missing stable data is explicit text rather than a fabricated release.

## Do's and Don'ts

### Do:
- **Do** retain exact Desktop palette values and the existing ship silhouette.
- **Do** keep SVGs self-contained and supply descriptive alternative text.
- **Do** give both editions the same card and heading treatment.

### Don't:
- **Don't** add external fonts, scripts, poster imagery or raster dependencies to shipped SVGs.
- **Don't** present prereleases or unknown release data as stable downloads.
- **Don't** apply this scoped README system to application UI without a separate design decision.
