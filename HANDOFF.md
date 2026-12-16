2026-12-16 21:38 UTC+8 - Cadris v1.1.1 release handoff

This snapshot reflects the state at preparation time. Branches, PRs, issues, release assets and CI may have changed. Recheck them before acting.

## Release

- Prepared master for v1.1.1 on top of ab8bdcb. See docs/task-log.md tasks 39 and 40, docs/project-review-2026-12-16.md and .agents/skill-sources.json. The local design-taste-frontend skill remains ignored as configured.
- The master push triggers .github/workflows/ci.yml. Verify the push run by SHA, remote tag and public v1.1.1 assets. Do not duplicate the workflow's tag creation. The post-push result belongs to GitHub Actions and the release record.
- Use docs/release-smoke-test.md for native device checks. Package hashes alone do not establish platform signing, installation, physical card ejection or updater readiness.

## Suggested Skills

Use cadris-release-check for release verification, cadris-backup-integrity for disposable card tests, cadris-tauri-contracts for IPC and migrations, cadris-image-performance for profiling, and handoff before future commits.
