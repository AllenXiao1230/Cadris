# Cadris Handoff

> Written at: 2026-12-16 19:46 (UTC+8)
> Note to next agent: Every claim below was verified at the timestamp above, but repository state (branches, CI runs, tags, releases, issues) may have moved on. Verify `git status`, `git log -n 5`, and GitHub Actions before acting.

## Current State

- **Branch / Release**: `master` — **v1.0.0** (Phase 3B) is released; this follow-up commit applies a live-browser GUI polish pass guided by `design-taste-frontend` (tasteskill 2.5.1) + `impeccable` product-UI rules (`docs/product.md`), keeping `package.json` / `Cargo.toml` / `tauri.conf.json` at `1.0.0` so `.github/workflows/ci.yml` runs CI checks without re-releasing.
- **SQLite Schema**: **Schema v15** (`library_photos` includes `gps_lat`, `gps_lon`, `gps_place`).
- **What Changed in This GUI Polish Pass** (see `docs/task-log.md` Task 37):
  - **Empty Hero Alignment (`src/styles/App.css`)**: Fixed `.empty-actions` flex stretch & margin mismatch so "開啟照片資料夾" and "多卡匯入工作台" render as matching `46px` pill CTAs.
  - **Unified Liquid Glass Dialog Controls (`src/components/dialogs/ProofingPackDialog.tsx`, `src/styles/App.css`)**: Added `<GlassLayer optics={GLASS_DIALOG_OPTICS} />`, replaced text `"×"` close button with `<Icon name="close" />`, spanned the 5th form field full-width (`.proofing-field-full`), and styled shared `.modal-header .icon-button` + `.modal-actions button` / `.primary-action` pills across dialogs.
  - **Loupe Inspector & True RAW Histogram (`src/styles/App.css`)**: Narrowed legacy `aside label` rule to `aside .loupe-decision-pill` (eliminating stray pill borders around GPU EV slider & auto-reset checkbox) and upgraded `.histogram-raw-channels` to a 3-column tabular grid.
  - **Toolbar & Responsive Polish (`src/components/layout/LibraryToolbar.tsx`, `src/styles/App.css`, `src/App.tsx`)**: Aligned `.live-ingest-toggle` to `36px` matching sibling toolbar pills, updated search placeholder to include `地點`, repositioned `.shortcut-toast` cleanly on both desktop and `<=760px` viewports so it never overlaps expanded filter bars or wrapped bottom docks, suppressed non-keyboard `.stage:focus` outline in favor of `:focus-visible`, added subtle card hover lift + inner thumbnail zoom (guarded by `prefers-reduced-motion: reduce`), themed `::selection` / `caret-color`, and added a `<SettingsPage>` `Suspense` loading state.
- **Verification Status (Local before push)**:
  - `pnpm test:contrast`: **64/64 passed** (0 hardcoded colors, 0 undefined CSS variables)
  - `impeccable detect --json`: **`[]` (0 findings)**
  - `pnpm build`: **0 errors**
  - `pnpm test` (Vitest): **14 files, 54/54 passed**
  - Playwright E2E (`CI=1`): **56/56 passed**

## Next Suggested Follow-Ups

1. Monitor GitHub Actions `CI & Release` run on `master` to confirm CI checks pass across platforms.
2. Optional signing setup for in-app auto-updater: generate a Tauri updater keypair (`pnpm tauri signer generate`) and add `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and `TAURI_SIGNING_PUBLIC_KEY` to GitHub repository secrets so future releases automatically publish signed `latest.json`.
3. Real-device smoke verification using `docs/release-smoke-test.md` on macOS, Windows, and Linux; bump to `v1.0.1` when ready to ship a patch release containing this GUI polish pass.

## Environment & Workflow Reminders

- **Unified CI**: `.github/workflows/ci.yml` auto-detects new versions on `master` push and creates the git tag + public GitHub Release in strictly 1 Actions run. Never push manual release tags separately.
- **Windows PowerShell 5.1**: Use `pnpm.cmd` instead of `pnpm` (ExecutionPolicy blocks `pnpm.ps1`); run Playwright as `$env:CI = "1"; pnpm.cmd exec playwright test --workers=2`.
- **Theme Contrast Gate**: `scripts/check-theme-contrast.mjs` rejects any hardcoded color literal or undefined `var(--...)` in `src/styles/App.css`.
- **Graphify**: Refresh with `.\.venv\Scripts\graphify.exe update .` on Windows (`.venv/bin/graphify update .` on macOS/Linux).
- **Non-Negotiables**: Strictly non-destructive (never move/delete/overwrite originals; Windows never writes EXIF/`IPropertyStore`), zero-account offline-first privacy, and green is never used as the interface emphasis color (`docs/product.md`).

## Suggested Skills

- `design-taste-frontend`: Live-browser visual review & tasteskill polish for UI surfaces.
- `impeccable`: Craft-floor checks, contrast/a11y auditing, and product-UI refinement.
- `security-audit`: Run diff-review on every substantive change before release.
- `handoff`: Overwrite `HANDOFF.md` before every substantive commit and push.
- `graphify`: Query/update the codebase knowledge graph (`graphify-out/`).
- `ponytail`: Keep implementations minimal, crisp, and free of over-engineering.
