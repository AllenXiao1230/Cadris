2026-12-17 01:18 UTC+8 - Cadris v1.3.1 CI speed optimization handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- Verified published `v1.3.0` release (`Run #49849474072`) via `cadris-release-check --published`: all 6 installers, 3 `.sig` files, `latest.json` (`darwin-aarch64`, `linux-x86_64`, `windows-x86_64`), SHA-256 checksums, and structured Release Notes passed.
- Applied 4 CI & build speed optimizations in `.github/workflows/ci.yml` and `src-tauri/Cargo.toml`:
  1. Switched `[profile.release]` to `lto = "thin"` and `codegen-units = 4`.
  2. Parallelized `desktop-build` with `frontend`/`rust` (`cargo fmt`)/`security` while gating `publish` on all jobs, removing duplicate Linux `clippy`/`test`.
  3. Added `actions/cache@v4` for Playwright Chromium (Linux) and WebKit (macOS).
  4. Added `paths-ignore` for docs-only commits (`README.md`, `HANDOFF.md`, `AGENTS.md`, `docs/**`).
- Bumped version to `1.3.1` (`PATCH` per `docs/versioning.md`) and pushed to `origin master` to publish `v1.3.1` and benchmark the accelerated CI pipeline.

## Suggested Skills

Use `cadris-release-check` after `v1.3.1` CI finishes to verify published assets and compare wall-clock duration against `v1.1.1` (~18m), and follow `AGENTS.md` + `docs/versioning.md` before future pushes.
