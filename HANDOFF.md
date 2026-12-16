# Cadris Handoff

> Written at: 2026-12-16 18:22 (UTC+8)
> Note to next agent: Every claim below was verified at the timestamp above, but repository state (branches, CI runs, tags, releases, issues) may have moved on. Verify `git status`, `git log -n 5`, and GitHub Actions before acting.

## Current State

- **Branch / Release**: `master` — **Phase 3B (`v1.0.0`)** implemented, security-reviewed, verified locally, version-bumped to **`1.0.0`** (`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`), and pushed to trigger unified three-platform CI & Release (`.github/workflows/ci.yml`).
- **SQLite Schema**: Upgraded to **Schema v15** (`library_photos` adds `gps_lat REAL`, `gps_lon REAL`, `gps_place TEXT`, automatically migrated forward from earlier schemas).
- **What Shipped in `v1.0.0` (Phase 3B: C4 + C5)**:
  - **C4A — Lightweight Video (`.mp4`/`.mov`) & Apple Live Photo (`HEIC+MOV`)**:
    - Implemented RFC 7233 HTTP `Range` (`206 Partial Content`, `416`, `Accept-Ranges: bytes`, `Content-Range`, bounded 4 MiB chunks) in `src-tauri/src/core/protocol.rs` and wired `Range` headers in `src-tauri/src/lib.rs`.
    - Added `.mp4`/`.mov` media support in `src-tauri/src/core/paths.rs`, `src-tauri/src/core/thumbnails/mod.rs`, `src-tauri/src/commands/library.rs`, and `media-src` CSP in `src-tauri/tauri.conf.json` (zero FFmpeg dependency; video skipped during image thumbnail warmup; `ingest/planner.rs` preserves video classification).
    - Paired same-folder, same-stem `HEIC`/`JPG` + `MOV` as Apple Live Photos in `src/lib/library.ts`, with native `<video>` preview in `CachedPhotoImage.tsx` and interactive **`LIVE`** playback toggle in `LoupeView.tsx`.
  - **C4B — Offline EXIF GPS & Embedded World Cities Filter**:
    - Added `src-tauri/src/core/geo.rs` parsing EXIF GPS DMS coordinates (rejecting zero denominators & `(0, 0)` null-island placeholders) with a 100% offline embedded world cities & Taiwan counties dataset (`reverse_geocode_offline`).
    - Persisted `gps_lat`, `gps_lon`, `gps_place` in SQLite Schema v15 (`db.rs`, `scan.rs`, `models.rs`) and exposed offline location filtering, "含 GPS" toggle, search matching, and Loupe EXIF location readout.
  - **C4C — Offline Watermarked Client Proofing Pack (HTML → JSON Round-Trip)**:
    - Added `src-tauri/src/core/proofing.rs` and `export_proofing_pack` Tauri command: pure-Rust pixel watermark stamping (embedded 5×7 font), pure-Rust Base64 encoder, XSS-safe `<script>` JSON escaping, single-file HTML (`<=150` photos) / folder bundle (`index.html` + `images/`) auto-selection, and traversal/extension/symlink guards.
    - Added lazy-loaded `src/components/dialogs/ProofingPackDialog.tsx` in Delivery menu & Command Palette. Client JSON exports match `import_external_decisions(source: "json")` natively.
  - **C5 — Conditional Signed Auto-Updater & Official Linux Desktop Builds**:
    - Integrated `tauri-plugin-updater = "2"` (`src-tauri/Cargo.toml`, `capabilities/default.json`, `src-tauri/src/lib.rs`, `src-tauri/src/core/updater.rs`, `commands/tools.rs`, `SettingsPage.tsx`). When `CADRIS_UPDATER_PUBKEY` is provided at build time, in-app one-click signed updates activate; otherwise it gracefully falls back to GitHub Releases checking.
    - Upgraded `.github/workflows/ci.yml` to build official **`linux-x64`** (`ubuntu-22.04`, `.AppImage` + `.deb`) alongside macOS (`aarch64`) and Windows (`x64`), and conditionally generate & publish signed `latest.json` when `TAURI_SIGNING_PRIVATE_KEY` + `TAURI_SIGNING_PUBLIC_KEY` secrets are configured.
- **Verification Status (Local before push)**:
  - `pnpm audit:dependencies`: 0 vulnerabilities
  - `pnpm test:contrast`: 64/64 passed
  - `pnpm build`: 0 errors
  - `pnpm test` (Vitest): 14 files, 54/54 passed
  - Playwright E2E: 56/56 passed
  - `cargo fmt --check`: 0 diffs
  - `cargo clippy --all-targets -- -D warnings`: 0 warnings
  - `cargo test`: 66/66 passed (1 ignored memory probe)

## Next Suggested Follow-Ups

1. Monitor GitHub Actions run for `v1.0.0` across all 3 platforms (macOS `aarch64`, Windows `x64`, Linux `ubuntu-22.04` `.AppImage`/`.deb`) and verify public release assets + `SHA256SUMS.txt`.
2. Optional signing setup for in-app auto-updater: generate a Tauri updater keypair (`pnpm tauri signer generate`) and add `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and `TAURI_SIGNING_PUBLIC_KEY` to GitHub repository secrets so future releases automatically publish signed `latest.json`.
3. Real-device smoke verification using `docs/release-smoke-test.md` on macOS, Windows, and Linux.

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
