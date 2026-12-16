# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Photographers reviewing a local shoot on macOS, Windows or Linux. Their immediate job is to make a fast first-pass keep, reject, or rating decision without moving or deleting original files.

## Product Purpose

Cadris is a keyboard-first local photo-culling application. It makes first-pass selection fast while retaining decisions locally and, on macOS, reflecting keep and reject decisions in Finder tags.

## Positioning

Cadris combines Lightroom CC-inspired keyboard culling with a reversible, local-first workflow and Finder-tag visibility, so photographers can review a library without importing it into a separate catalog or risking originals.

## Operating Context

Users open a photo folder, inspect a grid or a single image, and use Z, X, U, 0–5, arrows, Space, Esc, and +/- during an uninterrupted review pass. They may consult EXIF data, filter by decision, search filenames, and choose whether decisions auto-advance.

## Capabilities and Constraints

- React and TypeScript interface packaged in Tauri 2 for macOS, Windows and Linux.
- Grid, loupe, multi-photo compare, and secondary-display views; folder scanning, filename/metadata search, decision/EXIF filters, color labels, ratings, notes, EXIF & ICC color-space metadata, 1:1 pixel zoom & diagnostics (histogram/clipping/focus peaking), optional local ONNX AI culling & SigLIP 2 multilingual semantic search / visual similarity stacking / Find Similar, non-destructive delivery (Copy Picks & in-place XMP merge), settings, and shortcut feedback.
- Z = keep (green Finder tag), X = reject (red Finder tag), U = clear decision; preserving this functional meaning is mandatory.
- Cadris does not move or delete original images.
- User-requested restyle: iOS 27 Liquid Glass direction; green must not be used as the interface emphasis color.

## Brand Commitments

- Name: Cadris (`cadris` in lowercase geometric sans-serif wordmark).
- Tagline: `Find the frames worth keeping.`
- Brand Identity Standard: **Concept 09.1 Pure Single-Line Monochrome (`Monochrome V1.0`)**.
  - Core mark: single unbroken uniform-width monoline `C` with round caps/joins (`public/cadris-logo.svg`, `public/favicon.svg`, `docs/assets/cadris-brand-banner.svg`, `src-tauri/icons/`).
  - Official monochrome tone matrix: Pure Black Positive (`#000000` on `#FFFFFF`), Pure White Reversed (`#FFFFFF` on `#000000` for dark UI/menu bar/watermarks), Midnight Navy (`#0D1B2A` on `#F8FAFC`), Cool Silver (`#94A3B8` on `#1E293B`).
  - Lockup geometry: `0.35H` icon-to-wordmark gap, minimum `1x` safe clear space around the lockup, horizontal lockup minimum `100px` / `25mm` (switch to Standalone Icon below this), standalone icon minimum `16px` / `6mm`.
  - Platform icons & optical stroke compensation: macOS `>= 64px` uses Viewfinder Corner Badge (single-line `C` + 4 corner brackets on `#000000` squircle); Windows uses Midnight Navy `#0D1B2A` square with `#FFFFFF` Standalone `C` (no outer brackets); `<= 32px` (including `32x32.png`, `Square30x30Logo.png`, `16–32px` ICO frames, and `favicon.svg`) removes outer brackets and optically thickens the monoline stroke for non-Retina pixel clarity.
  - Strict monochrome don'ts: never use double lines/parallel rails, outer decorative frames/rings, stretching/rotation/re-spacing, low-contrast pairings, drop shadows, outer glow, gradient fills, or bevel/emboss effects on the brand mark.
- Voice: calm, direct, photographer-oriented, and reassuring about library safety.
- Product behavior remains keyboard-first; visual redesign must not reduce image-review focus.

## Evidence on Hand

- Brand identity assets: `public/cadris-logo.svg`, `public/favicon.svg`, `docs/assets/cadris-brand-banner.svg`, `src-tauri/icons/` (derived from *Cadris 09.1 單色品牌標誌排列與使用規範手冊 / Monochrome V1.0*).
- Current UI: `src/App.tsx`, `src/styles/App.css`, `src/components/`.
- Desktop configuration: `src-tauri/tauri.conf.json`.
- Architecture and IPC reference: `docs/architecture.md`.
- Product behavior and keyboard reference: `README.md`.

## Product Principles

1. The photograph, not the application chrome, holds the viewer's attention.
2. Every decision is fast, legible, and safe to correct.
3. Keyboard flow is first-class without excluding mouse or assistive-technology users.
4. Native file-library trust is never compromised for visual effect.

## Accessibility & Inclusion

The entire core review path must remain keyboard operable. Decision state must not rely on color alone, controls need visible focus, and status feedback must be exposed to assistive technology.
