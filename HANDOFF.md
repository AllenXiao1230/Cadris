2026-12-17 11:06 UTC+8 - Cadris v1.3.4 full-skill audit fixes & 4 new domain skills release handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- Completed a full 13-skill audit on `master` and released **`v1.3.4`** (`PATCH` per `docs/versioning.md`), including P0/P1 remediation, 4 new domain skills, and refreshed `graphify-out/`:
  - **P0 Fixes**:
    - `src-tauri/src/core/paths.rs`, `src-tauri/src/core/ingest/engine.rs`, `src-tauri/src/core/copy_picks.rs`: added `persist_temp_path_noclobber` / `persist_named_temp_noclobber` with exFAT/FAT32/SMB `ENOTSUP`/`EPERM`/`EINVAL` safe fallback (rejecting existing targets/symlinks via `symlink_metadata`), fixed `next_suffixed_path` symlink handling and `renamed` count, preserved partial dual-write records on mid-finalize cancel, and fixed `retry_failed_entries` stale warnings & retry-cancel lockout.
    - `src-tauri/src/core/thumbnails/decode.rs`: excluded `RAW_EXTENSIONS` from `create_rust_thumbnail` so TIFF-based RAWs (NEF/ARW/DNG/CR2/ORF/RW2) never decode tiny IFD0 thumbnails as `Original`; lowered `create_platform_thumbnail` `Original` budget reservation to 256 MiB and kept `ImagePermit` alive across JXL/rawler writes.
    - `src-tauri/src/core/thumbnails/raw_preview.rs`, `src-tauri/src/core/scan.rs`, `src-tauri/src/core/ingest/planner.rs`: replaced whole-file `kamadak-exif` reads with seek-based `read_raw_exif_orientation` and bounded `read_bounded_exif` (<= 2 MiB, supporting TIFF-RAW, Canon CR3 `CMT1` box, and Fujifilm RAF).
  - **P1 Security, Contracts, Backend & CI**:
    - `src-tauri/src/core/db.rs`: reject symlinks/non-files on `manifest.sqlite` and `-wal`/`-shm`/`-journal` before `Connection::open`, set `busy_timeout(3000ms)` immediately after open.
    - `src-tauri/src/commands/sessions.rs`: validate `.cadris` and `.cadris/snapshots` are non-symlink directories within `canonical_root`.
    - `.github/workflows/ci.yml`: split macOS non-release build (ad-hoc, no signing secrets) from release bundle signing gated on `should_release == 'true'`.
    - `src-tauri/src/core/export.rs`, `src-tauri/src/core/faces.rs`, `src-tauri/src/core/ai.rs`, `src-tauri/src/core/assistance.rs`, `src-tauri/src/models.rs`, `src-tauri/src/core/thumbnails/cache.rs`, `src-tauri/src/core/raw_engine.rs`: sanitized JSON-imported `iptc`/`note`, added `download_lock` + exact byte check + `symlink_metadata` in `faces.rs`, replaced `.expect()` in `ai.rs`, removed redundant session clone in `assistance.rs`, added `skip_serializing_if = "Option::is_none"` on serialized `Option<T>` model fields, and wired `PreviewState::evict_preview_paths` into background cache pruning.
    - `.agents/skills/cadris-release-check/scripts/check.py`: added macOS CA bundle fallback (`certifi` / `/etc/ssl/cert.pem`) so `--published` works out of the box on macOS Python 3.14.
  - **P1 Frontend UI, A11y & React Performance**:
    - `src/components/review/GpuLoupeCanvas.tsx`, `SecondaryLoupeApp.tsx`, `LoupeView.tsx`, `src/lib/format.ts`: guarded WebGL2 transient context loss, added initial-sync race guard in secondary loupe, nullish checks (`!= null`).
    - `src/components/dialogs/{PeopleDialog,IptcDialog,ProofingPackDialog}.tsx`, `src/styles/App.css`, `src/components/settings/SettingsPage.tsx`, `src/components/ingest/IngestWorkspace.tsx`: added `data-glass-host=""`, `.modal-dialog button.secondary` theme-token styling, radiogroup keyboard navigation, proper heading hierarchy, `aria-expanded`, `<progress>` labels, and table `scope="col"`.
    - `src/hooks/{useViewportPanZoom,useHardwareController,usePeopleClustering,useCommandPaletteItems,useReviewActions}.ts`, `src/App.tsx`: removed dead states, guarded `listen()` rejections, fixed `useMemo` deps and Loupe focus-stealing effect when dialogs are open, parallelized batch IPC calls.
  - **New Skills & Knowledge Graph**:
    - Added `.agents/skills/cadris-metadata-color/SKILL.md`, `.agents/skills/cadris-offline-ai/SKILL.md`, `.agents/skills/cadris-loupe-gpu/SKILL.md`, and `.agents/skills/cadris-native-platform/SKILL.md`; updated `.agents/skills/cadris-tauri-contracts/SKILL.md`.
    - Refreshed `graphify-out/` via `.venv/bin/graphify update .`.
  - **Verification**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (77 passed, 0 failed, 1 ignored — including 4 new regression tests), `pnpm test:contracts` (80/80 commands, 12/12 events, 72 param contracts), `pnpm test:contrast`, `pnpm test` (17 files / 58 passed), `pnpm build`, and `check.py --published` all pass.
- **Release Status**: Synced all 4 version files (`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`) to `1.3.4`, added `docs/release-notes/v1.3.4.md`, updated `docs/task-log.md`, and pushed to `origin master` so CI builds, signs, tags, and publishes `v1.3.4`.

## Suggested Skills

- `cadris-release-check`: Verify version sync before pushing `v1.3.4` and verify published GitHub Release assets after CI finishes.
- `cadris-backup-integrity`, `cadris-metadata-color`, `cadris-offline-ai`, `cadris-loupe-gpu`, `cadris-native-platform`, `cadris-tauri-contracts`: Domain checklists for any follow-up work in their respective areas.
