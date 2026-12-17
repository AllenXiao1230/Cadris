2026-12-17 11:50 UTC+8 - Cadris v1.3.4 released & Dual-Pane Finder Backup Redesign Plan committed

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- **`v1.3.4`** (`efd804e`) is tagged and published on `origin/master`.
- Completed `/grill-me` design alignment for redesigning the Backup workspace into a **Dual-Pane Finder layout with date filtering** and saved the full engineering specification to `docs/ingest-dual-pane-plan.md`:
  - **Left Pane (Source)** + **Right Pane (Destination: lazy single-level disk listing merged with virtual planned files)**; collapsible right-side rules drawer (collapsed by default).
  - **WYSIWYG Date Filter (`全部 / 今日 / 指定日期` + detected-date chips)** that controls both visibility (auto-hiding empty folders on both panes) and actual backup scope, plus granular left-pane folder/file selection with RAW+JPG `pairKey`-linked toggling.
  - **Partial-backup safe-eject guardrails**: disables `autoEject` and shows explicit remaining-files warning whenever date filtering or manual exclusions leave unselected files on a card.
  - Planned implementation phases (Phase 1 Rust contracts/tests → Phase 2 `ingestTree.ts` → Phase 3 dual-pane UI/a11y → Phase 4 E2E & `v1.4.0` `MINOR` release).
- Committed `docs/ingest-dual-pane-plan.md` and `HANDOFF.md` as a pure docs planning commit (covered by `.github/workflows/ci.yml` `paths-ignore`; app version remains `1.3.4` until implementation begins).

## Suggested Skills

- `cadris-backup-integrity`, `cadris-tauri-contracts`, `cadris-native-platform`, `impeccable`, `vercel-react-best-practices`: Read before starting Phase 1–4 implementation of `docs/ingest-dual-pane-plan.md`.
- `cadris-release-check`: Verify published `v1.3.4` assets or pre-push checks when `v1.4.0` is ready.
