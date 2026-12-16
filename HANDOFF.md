2026-12-17 01:47 UTC+8 - Cadris v1.3.2 thumbnail deadlock fix handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- Root-caused the "all images stuck on gray loading shimmer with zero preview failures" bug on macOS via live thread sampling:
  - Running `thumbnail_for` inside Rayon `THUMBNAIL_POOL.install()` allowed `rawler` / `jxl-oxide` internal Rayon parallelism (while holding an `image_budget::ImagePermit`) to work-steal another `thumbnail_for` onto the same thread and re-enter `image_budget::reserve()`, causing a permanent nested-permit deadlock that also blocked all `cadris-protocol` workers on `BUDGET.admission`.
- Fixed in `src-tauri/src/core/thumbnails/mod.rs`, `src-tauri/src/commands/library.rs`, `src-tauri/src/core/scan.rs`, and `src-tauri/src/core/protocol.rs`:
  1. Replaced Rayon `THUMBNAIL_POOL` and `WARMUP_POOL` with non-work-stealing `ThumbnailConcurrencyLimiter` (on Tokio blocking threads) and dedicated `std::thread::scope` warmup threads.
  2. Bypassed the heavy pixel-decode `image_budget` lock in `protocol.rs` for small cached previews and range chunks (`<= 4 MiB`).
  3. Added regression tests `thumbnail_slot_does_not_deadlock_when_worker_uses_rayon_while_holding_image_budget` (`src-tauri/src/tests.rs`) and `small_cached_preview_bypasses_saturated_image_budget` (`src-tauri/src/core/protocol.rs`).
- Verified `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (73 passed), `pnpm test:contracts` (72 checked), `pnpm test` (56 passed), `pnpm build`, and `cadris-release-check` version alignment.
- Bumped version to `1.3.2` (`PATCH` per `docs/versioning.md`), added `docs/release-notes/v1.3.2.md`, updated `docs/task-log.md`, and pushed to `origin master` to publish `v1.3.2`.

## Suggested Skills

Use `cadris-release-check` after `v1.3.2` CI completes to verify published release assets and updater signatures, and `cadris-image-performance` if benchmarking cold thumbnail or RAW preview latency after the pool change.
