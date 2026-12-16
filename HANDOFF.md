# Cadris Handoff

> Written at: 2026-12-16 16:36 (UTC+8)
> Note to next agent: Every claim below was verified at the timestamp above, but repository state (branches, CI runs, tags, releases, issues) may have moved on. Verify `git status`, `git log -n 5`, and GitHub Actions before acting.

## Current State

- **Branch / Release**: `master` — **Phase 3A (`v0.13.0`)** implemented, security-reviewed, verified locally, version-bumped to `0.13.0` (`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`), and pushed to trigger unified CI & Release (`.github/workflows/ci.yml`).
- **SQLite Schema**: Remains at **Schema v14** (100% forward-compatible with `v0.12.0` libraries; zero migration risk).
- **What Shipped in `v0.13.0` (Phase 3A: C1 + C2 + C3)**:
  - **C1 — WebGL2 GPU Loupe Diagnostics**: Added `src/lib/gpuLoupe.ts`, `src/components/review/GpuLoupeCanvas.tsx`, and `src/lib/gpuLoupe.test.ts`; integrated into `src/components/review/LoupeView.tsx` with single-pass GPU clipping (`J`), full-resolution Sobel focus peaking (`P`), linear-space temporary `±2 EV` exposure simulation, highlight-preserving Shadow Boost (`+1`–`+3`), `R / G / B / Luma` channel inspection, auto-reset on photo switch, and graceful 2D Canvas Worker / CSS fallback when WebGL2 is unavailable.
  - **C2 — Next-Gen Formats (`.jxl` / `.avif`) & Pure-Rust `rawler` Engine**: Extended `src-tauri/src/core/paths.rs` (`IMAGE_EXTENSIONS`) and `src-tauri/src/core/thumbnails/mod.rs` (`image/avif` direct original serving). Added `src-tauri/src/core/raw_engine.rs` integrating pure-Rust `jxl-oxide = "0.12.6"` (`rayon` + `moxcms`) and `rawler = "0.8.0"` for both cross-platform RAW decode fallback (Windows without Raw Image Extension / Linux / missing embedded JPEG) and on-demand True RAW Sensor Histogram (`compute_raw_histogram` Tauri command with 64-entry memory LRU cache). Upgraded `src/components/review/LoupeHistogram.tsx` with `預覽 JPG` / `真 RAW` toggle, bit-depth badge, and per-channel R/G/B raw highlight clip percentages.
  - **C3 — Multi-Card Dual-Destination Ingest & Studio Live Ingest**: Included and hardened the multi-card read-only Ingest workbench (`src-tauri/src/core/ingest/`, `src-tauri/src/commands/ingest.rs`, `src/hooks/useIngest.ts`, `src/components/ingest/IngestDialog.tsx`, `src/lib/ingestPresets.ts`, `src/types/ingest.ts`) with nested primary/secondary overlap rejection and non-Tauri mock safety; upgraded `src-tauri/src/core/watcher.rs` with two-sample size + file-lock write-stability probing; added `src/lib/liveIngest.ts` + Studio Live Ingest (`即時追隨`) toggle in `LibraryToolbar.tsx`, `useCommandPaletteItems.ts`, and `src/App.tsx` (flicker-free background incremental scan, auto-follow latest + secondary monitor sync, auto-pause on manual older-photo navigation with one-click resume).
  - **Security Diff Review Fixes**: Hardened Linux `eject_volume` mount depth validation (`src-tauri/src/core/ingest/volumes.rs`), sanitized Markdown handover report cells against table breakout/control chars (`src-tauri/src/core/ingest/engine.rs`), and added color-matrix length pre-checks in `raw_engine.rs` (`can_safely_develop`) to prevent `rawler` `unimplemented!()` release aborts.
- **Verification Status (Local before push)**:
  - `pnpm audit:dependencies`: 0 vulnerabilities
  - `pnpm test:contrast`: 64/64 passed
  - `pnpm build`: 0 errors
  - `pnpm test` (Vitest): 14 files, 53/53 passed
  - Playwright E2E: 55/55 passed
  - `cargo fmt --check`: 0 diffs
  - `cargo clippy --all-targets -- -D warnings`: 0 warnings
  - `cargo test`: 60/60 passed (1 ignored memory probe)

## Next Planned Work — Phase 3B (`v1.0.0`: C4 + C5)

The user already approved the Phase 3B scope during the `/grill-me` interview (recorded in the Phase 3A blueprint appendix). After confirming `v0.13.0` CI & Release passes cleanly on GitHub Actions, execute **Phase 3B (`v1.0.0`)**:
1. **C4 — Offline Ecosystem Extensions**:
   - Lightweight short video (`.mp4`/`.mov`) & Apple Live Photo (`HEIC+MOV` same-stem pairing badge) via chunked HTTP `Range` (`206 Partial Content`) streaming in `src-tauri/src/core/protocol.rs` and `media-src` CSP update in `src-tauri/tauri.conf.json` (no editing, zero FFmpeg dependency).
   - EXIF GPS lat/lon parsing into SQLite (Schema v15) + embedded compact offline world cities reverse-geocoding dataset for 100% offline country/city filtering.
   - Offline watermarked Client Proofing Pack exporter (self-contained single-file HTML for <=150 photos, optional folder bundle above 150) whose client selections export JSON re-importable directly via Cadris's existing `import_external_decisions`.
2. **C5 — `v1.0.0` Release Engineering**:
   - `tauri-plugin-updater` signed in-app auto-updater with conditional `latest.json` generation in `.github/workflows/ci.yml` (graceful fallback to GitHub Releases check when signing secrets are not configured).
   - Official `ubuntu-22.04` Linux `.AppImage` / `.deb` desktop bundle job in `.github/workflows/ci.yml`.

## Environment & Workflow Reminders

- **Unified CI**: `.github/workflows/ci.yml` auto-detects new versions on `master` push and creates the git tag + public GitHub Release in strictly 1 Actions run. Never push manual release tags separately.
- **Windows PowerShell 5.1**: Use `pnpm.cmd` instead of `pnpm` (ExecutionPolicy blocks `pnpm.ps1`); run Playwright as `$env:CI = "1"; pnpm.cmd exec playwright test --workers=2`.
- **Theme Contrast Gate**: `scripts/check-theme-contrast.mjs` rejects any hardcoded color literal or undefined `var(--...)` in `src/styles/App.css`.
- **Graphify**: Refresh with `.\.venv\Scripts\graphify.exe update .` on Windows (`.venv/bin/graphify update .` on macOS/Linux).
- **Non-Negotiables**: Strictly non-destructive (never move/delete/overwrite originals; Windows never writes EXIF/`IPropertyStore`), zero-account offline-first privacy.

## Suggested Skills

- `security-audit`: Run diff-review on every substantive change before release.
- `handoff`: Overwrite `HANDOFF.md` before every substantive commit and push.
- `graphify`: Query/update the codebase knowledge graph (`graphify-out/`).
- `ponytail`: Keep implementations minimal, crisp, and free of over-engineering.
