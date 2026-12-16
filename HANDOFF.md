2026-12-17 00:20 UTC+8 - Cadris v1.2.0 release handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Release

- Prepared master for v1.2.0. See `docs/task-log.md` task 41, `docs/release-notes/v1.2.0.md`, `.github/workflows/ci.yml`, and `.agents/skills/cadris-release-check/scripts/check.py`.
- GitHub Actions repository secrets for Tauri updater signing are configured. Do not expose or commit private keys.
- Pushing `master` triggers `.github/workflows/ci.yml`, which builds all three platforms with updater signing enabled, generates structured Release Notes (from `docs/release-notes/<tag>.md` or categorized commits since the previous tag), produces `.sig` files and `latest.json`, and publishes tag `v1.2.0` and the GitHub Release. Do not manually create or push tags.
- After CI completes, run `cadris-release-check` (`check.py --published`) to verify SHA-256 checksums, `latest.json`, platform `.sig` signatures, and Release Notes.
- Remaining hardware/OS verification items (physical SD card ejection/swap, physical dual-display, Windows native WIC HEIC/RAW, Linux `.AppImage`/`.deb` smoke tests) are tracked in `docs/release-smoke-test.md`.

## Suggested Skills

Use `cadris-release-check` for post-push v1.2.0 verification (including `latest.json` and `.sig`), `cadris-backup-integrity` for disposable card tests, `cadris-tauri-contracts` for IPC and migrations, `cadris-image-performance` for profiling, and `handoff` before future commits.
