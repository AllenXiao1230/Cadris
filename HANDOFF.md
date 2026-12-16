2026-12-17 00:45 UTC+8 - Cadris v1.3.0 CI updater config fix handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- Fixed two CI release build failures observed on the earlier `v1.2.0` run (`#49844430409`):
  1. Tauri v2 bundler required `plugins.updater` (`pubkey` + `endpoints`) whenever `bundle.createUpdaterArtifacts: true` is enabled.
  2. Windows `pwsh` → `pnpm.cmd` stripped double quotes from inline JSON `--config '{...}'`.
- Updated `.github/workflows/ci.yml` across macOS, Windows, and Linux to generate a temporary `src-tauri/tauri.updater.conf.json` (with both `bundle.createUpdaterArtifacts: true` and `plugins.updater`) and pass `--config src-tauri/tauri.updater.conf.json`.
- Because neither `v1.2.0` nor `v1.3.0` had been tagged remotely (latest remote tag was still `v1.1.1`), version remains `1.3.0` so this push publishes the clean `v1.3.0` release with signed updater artifacts and structured Release Notes.
- After CI finishes, run `cadris-release-check` (`check.py --published`) to verify all three-platform assets, SHA-256 checksums, `latest.json`, and `.sig` signatures.

## Suggested Skills

Use `cadris-release-check` to verify the published `v1.3.0` release and `latest.json`, and follow `AGENTS.md` + `docs/versioning.md` before future `master` pushes.
