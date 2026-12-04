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
    fontSize: "28px"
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
  action: "12px"
spacing:
  card-inset: "36px"
  banner-inset: "40px"
  version-inset: "22px"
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

Display is 64px on the wide banner and 43px on mobile. Compact card platform titles use 28px/650; architecture uses 22px/600. Supporting banner text uses 30/23px and 22/18px desktop/mobile. Metadata and action labels use 18px; independent version links use 21px/600. Sizes are SVG user units before README image scaling.

## Layout

Wide/mobile banners are 1200×300 and 600×300. Three adjacent image fragments use widths 38%, 30% and 32%, with matching cropped viewBoxes. Their `<picture>` sources switch at max-width 600px. The first two fragments contain the edition-version labels and link independently to their release pages; no separate buttons sit below the banner. Download tiles use a 400×210 viewBox at width 260 and occupy one shared Markdown paragraph: Windows, Linux and Android fit one desktop row; narrow hosts wrap naturally. No statistics banner or separate edition heading blocks are displayed.

**The Edition Parity Rule.** Desktop and Android use the same visual hierarchy; versions remain independent.

## Elevation & Depth

No drop shadows or motion are built. Each tile uses an elevated-to-background linear gradient, an upper-right gold radial wash fading from opacity .12 to zero, and a thin white gradient edge with .22/.04/.10 opacities. These are native SVG materials, not interactive elevation states.

## Shapes

Tiles use softly rounded outer corners; the inset download action uses the smaller radius. Platform symbols and the existing ship silhouette are vector paths, not font glyphs. The ship excludes inherited lettering.

## Components

### Banner

A compact brand panel with the ship, product name, short proposition and edition-version labels. The panel is rendered as three adjoining cropped images, with independent outer links for the Desktop and Android areas. These are HTML image links, not links embedded inside SVG.

### Download tile

Platform symbol and title lead; architecture, package type, size and release tag support the gold action. The whole image is a Markdown link to the actual stable release asset. The painted action is part of that image, not a separate HTML control. No custom hover, focus or pressed states exist; the host owns link behavior. Alternative text carries the download details.

### Version links

Two labels inside the continuous banner belong to independently linked image fragments. They open the corresponding stable release pages. Missing stable data links to all releases and is labeled honestly. The old standalone version buttons and statistics panel are removed.

## Do's and Don'ts

### Do:
- **Do** retain exact Desktop palette values and the existing ship silhouette.
- **Do** keep SVGs self-contained and supply descriptive alternative text.
- **Do** give both editions the same card and heading treatment.

### Don't:
- **Don't** add external fonts, scripts, poster imagery or raster dependencies to shipped SVGs.
- **Don't** present prereleases or unknown release data as stable downloads.
- **Don't** apply this scoped README system to application UI without a separate design decision.
