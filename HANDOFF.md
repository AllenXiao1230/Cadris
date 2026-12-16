2026-12-17 00:25 UTC+8 - Cadris v1.3.0 release handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Release

- Prepared master for v1.3.0. See `docs/task-log.md` task 42 and `docs/release-notes/v1.3.0.md`.
- Completed actionable code/test/doc items from Sections 3 & 4: `CommandPalette` `aria-activedescendant`, `CopyPicksDialog` full copyable failure list, XMP wording clarification, automated Tauri IPC parameter contract check (`pnpm test:contracts` wired into CI), split `e2e/ingest.spec.ts` + `e2e/mockTauri.ts`, `README.md` schema/version sync, and SemVer versioning guide.
- Pushing `master` triggers `.github/workflows/ci.yml` to build signed three-platform artifacts, `.sig`, `latest.json`, structured Release Notes, and publish tag `v1.3.0`. Do not manually create or push tags.
- Remaining items require physical hardware, external OS platforms, or upstream releases: physical SD card swap/eject, physical dual-display, Windows WIC HEIC/RAW smoke test, Linux `.AppImage`/`.deb` smoke test, screen-reader read-aloud check, `ort` 2.0.0 GA upgrade, and optional paid OS code-signing certificates.

## Suggested Skills

Use `cadris-release-check` after CI finishes to verify `v1.3.0` assets, `latest.json`, and `.sig`; `cadris-tauri-contracts` for IPC changes; `cadris-backup-integrity` for disposable card tests; `cadris-image-performance` for profiling; and `handoff` before future commits.
