2026-12-17 09:00 UTC+8 - Cadris v1.3.3 Loupe 200% zoom cap release handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- Capped single-photo (Loupe) zoom magnification at **200%** of original 1:1 pixels (`LOUPE_MAX_ACTUAL_SCALE = 2`):
  - `src/lib/constants.ts` & `src/lib/loupe.ts`: compute per-image `maxScale = Math.max(LOUPE_MIN_SCALE, Math.min(LOUPE_MAX_SCALE, 2 / fit))` in `measureLoupe` while keeping 1:1 (`nativeScale = 1 / fit`) at 100%.
  - `src/hooks/useViewportPanZoom.ts`, `src/components/review/LoupeView.tsx`, `src/App.tsx`, `src/components/layout/BottomDock.tsx`: clamp wheel, slider (`step="0.01"`), step buttons (disabled at bounds), and window-resize scaling cleanly at 200%.
  - Added `src/lib/loupe.test.ts`; verified `pnpm test` (58/58), `pnpm test:contracts` (72 checked), `pnpm build`, and `cadris-release-check` version alignment.
- Bumped version to `1.3.3` (`PATCH` per `docs/versioning.md`), added `docs/release-notes/v1.3.3.md`, updated `docs/task-log.md`, and pushed to `origin master` to trigger CI build, signing, tagging, and release publishing for `v1.3.3`.

## Suggested Skills

Use `cadris-release-check` after `v1.3.3` CI completes to verify published installers, `.sig` updater signatures, `latest.json`, and `SHA256SUMS.txt`.
