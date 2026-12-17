2026-12-17 13:29:02 +08:00

This snapshot reflects the state at the time above. Branches, workflow runs, tags, releases and issues may have changed. Check live state before acting.

## Cadris v1.4.0

- Implementation and automated checks for the dual-pane backup workspace are documented in docs/ingest-dual-pane-plan.md, docs/architecture.md and task 47 in docs/task-log.md. Release notes are in docs/release-notes/v1.4.0.md. All four local versions agree.
- The macOS non-release push now builds and verifies the ad-hoc DMG expected by artifact upload. Local event simulation covered push, PR and manual build conditions. A release run exercises the separate release path.
- At handoff the release commit is being prepared for master. Check CI & Release for the pushed SHA, the generated v1.4.0 tag, all three builds and the published assets. Use the release checker with --published after publication.
- Windows local tests used temporary files and simulated cards. Physical media, device ejection and native installation on each OS still need the checks in docs/release-smoke-test.md.

## Suggested Skills

- cadris-release-check and cadris-native-platform for CI and artifact verification.
- cadris-backup-integrity, cadris-tauri-contracts and playwright-interactive for backup regression checks.
- handoff before the next commit.
