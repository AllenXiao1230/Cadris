2026-12-17 18:19:56 +08:00

This snapshot was accurate when written. Recheck branch, tag, release, CI and issue state before acting.

## Cadris v1.4.1

- Preparing a PATCH release on master from v1.4.0 (da9ff31). All four local versions agree. See docs/release-notes/v1.4.1.md, docs/task-log.md task 48 and docs/v1.4.0-project-review.md for changes, test coverage and limitations.
- After push, check CI & Release for the exact commit. Confirm the generated tag, all three native builds, public release, updater signatures and installer hashes with the release checker using --published. No manual tag is needed.
- Device ejection, installation and native storage behavior on physical hardware need separate checks per docs/release-smoke-test.md.

## Suggested Skills

- cadris-release-check and cadris-native-platform for release verification.
- cadris-backup-integrity, cadris-tauri-contracts and cadris-metadata-color for backup and sidecar regressions.
- handoff before the next commit.
