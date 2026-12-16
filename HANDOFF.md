# Cadris Handoff

> Written at: 2026-12-16 20:27 (UTC+8)
> Note to next agent: Every claim below was verified at the timestamp above, but repository state (branches, CI runs, tags, releases, issues) may have moved on. Verify `git status`, `git log -n 5`, and GitHub Actions before acting.

## Current State

- **Branch / Release**: `master` — bumped to **`v1.1.0`** (`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`) and pushed to trigger the unified three-platform CI & Release pipeline (`.github/workflows/ci.yml`), shipping the tasteskill GUI polish pass (Task 37) and isolated full-page `選片` / `備份` dual workspaces (Task 38).
- **SQLite Schema**: **Schema v15** (`library_photos` includes `gps_lat`, `gps_lon`, `gps_place`).
- **What Changed in This Dual-Workspace Isolation Pass** (see `docs/task-log.md` Task 38):
  - **Workspace State & Switcher (`src/types/photo.ts`, `src/components/layout/AppHeader.tsx`, `src/App.tsx`)**:
    - Added `Workspace = "cull" | "ingest"` (always defaults to `"cull"` on startup).
    - Added a fixed-position Liquid Glass segmented pill (`[ 選片 | 備份 ]`) right next to the brand logo in `AppHeader`. When a card backup job is running in the background, the `備份` tab displays an active indicator dot and live percentage badge.
    - Switching to `"ingest"` completely hides culling chrome (`CommandMenus`, folder picker, review progress, filter toggle, gallery, loupe, compare, bottom dock) and shows only the backup workspace status pill and refresh-cards button. Returning to `"cull"` preserves the open library, filter, view, and selection state without rescanning.
  - **Full-Page Isolated `IngestWorkspace` (`src/components/ingest/IngestWorkspace.tsx`, `src/hooks/useIngest.ts`, `src/styles/App.css`)**:
    - Replaced modal `IngestDialog.tsx` with full-viewport `IngestWorkspace.tsx` (no dimmed backdrop, no `1080px` modal cap, removed nested `<aside>` box border, enlarged dry-run preview table, clean responsive flex stack on `<900px`).
    - `useIngest` now accepts `active: boolean` + `onEnterCullWorkspace` so volume detection and debounced dry-run planning run automatically while in `"ingest"`, while background backup execution continues uninterrupted if the user switches back to `"cull"`.
  - **Strict Input & Hardware Isolation (`src/hooks/usePhotoKeyboard.ts`, `src/hooks/useCommandPaletteItems.ts`, `src/App.tsx`)**:
    - Added global shortcuts `Ctrl/⌘ + 1` (`選片`) and `Ctrl/⌘ + 2` (`備份`, keeping `Ctrl/⌘ + I` as alias) plus a dedicated `"工作區"` group in Command Palette (`Ctrl/⌘ + K`).
    - While in `"ingest"`, culling keyboard shortcuts (`Z/X/U`, `0–5`, `Space`, `C`, arrows, etc.), Gamepad/MIDI hardware controller actions, and drag-and-drop library opening are completely suppressed so background library state cannot be mutated accidentally.
  - **E2E Coverage (`e2e/cadris.spec.ts`)**: Added `isolates culling and card backup into separate full-page workspaces with keyboard switching`.
  - **Three-Platform CI & Release Fixes (`package.json`, `pnpm-lock.yaml`, `.github/workflows/ci.yml`)**:
    - Aligned `@tauri-apps/api` (`2.13.0`) and `@tauri-apps/plugin-dialog` (`2.9.0`) with Rust `Cargo.lock` (`tauri 2.13.1`, `tauri-plugin-dialog 2.9.0`) so `pnpm tauri build` passes Tauri's JS/Rust minor-version check on all platforms.
    - Guarded empty `EXTRA_ARGS` array expansion in `.github/workflows/ci.yml` for macOS Bash 3.2 under `set -u`.
    - Upgraded Linux desktop runner from `ubuntu-22.04` (GLIBC 2.35) to `ubuntu-24.04` with `libfuse2t64`, `xdg-utils`, and `NO_STRIP: true` to satisfy `ort-sys 2.0.0-rc.15` GLIBC 2.38+ symbols and avoid `linuxdeploy` `.relr.dyn` strip errors.
- **Verification Status (Local before push)**:
  - `pnpm audit:dependencies`: **0 vulnerabilities**
  - `pnpm test:contrast`: **64/64 passed** (0 hardcoded colors, 0 undefined CSS variables)
  - `impeccable detect --json`: **`[]` (0 findings)**
  - `pnpm build`: **0 errors**
  - `pnpm test` (Vitest): **14 files, 54/54 passed**
  - Playwright E2E (`CI=1`): **57/57 passed**
  - `cargo fmt --check` & `cargo clippy --all-targets -- -D warnings`: **0 warnings**
  - `cargo test`: **66/66 passed** (1 ignored)
  - `pnpm tauri build --no-bundle` (Windows release binary): **Built cleanly**

## Next Suggested Follow-Ups

1. Monitor GitHub Actions `CI & Release` run for `v1.1.0` across all 3 platforms (macOS `aarch64`, Windows `x64`, Linux `ubuntu-22.04` `.AppImage`/`.deb`) and verify the auto-created `v1.1.0` GitHub Release assets + `SHA256SUMS.txt`.
2. Optional signing setup for in-app auto-updater: generate a Tauri updater keypair (`pnpm tauri signer generate`) and add `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and `TAURI_SIGNING_PUBLIC_KEY` to GitHub repository secrets.
3. Real-device smoke verification using `docs/release-smoke-test.md` on macOS, Windows, and Linux.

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
