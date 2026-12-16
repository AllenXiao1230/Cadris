2026-12-17 00:38 UTC+8 - Cadris README redesign & versioning policy handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Current State

- Redesigned `README.md` for first-time visitors and photographers (non-technical overview, core features, supported formats, quick start, and clean hyperlink directory).
- Extracted developer setup, build commands, directory layout, technical specs, full shortcut reference, and troubleshooting into `docs/development.md`.
- Formalized SemVer versioning and mandatory AI pre-push version decision rules in `docs/versioning.md` and `AGENTS.md` (every push to `master` must be evaluated by AI for `MAJOR.MINOR.PATCH` before pushing, unless the user explicitly asks for a non-release push).
- Committed and pushed these documentation and policy updates on `master` without bumping past `1.3.0` (per explicit user request for a non-release docs push).
- Earlier `v1.2.0` (`c173875`) and `v1.3.0` (`470f420`) pushes are in GitHub Actions; recheck their status and run `cadris-release-check --published` after completion.

## Suggested Skills

Use `cadris-release-check` to verify published `v1.2.0`/`v1.3.0` assets and `latest.json`, `handoff` before committing and pushing, and follow `AGENTS.md` + `docs/versioning.md` to decide the version number before every `master` push.
