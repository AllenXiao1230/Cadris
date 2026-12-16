## Graphify

Use the project environment for Graphify. On Windows, run `.\.venv\Scripts\graphify.exe` in place of `graphify` or activate `.\.venv\Scripts\Activate.ps1` first. On macOS and Linux use `.venv/bin/graphify`. If setting up a fresh checkout, create a Python 3.12–3.14 virtual environment at `.venv` and install `graphifyy==0.9.130` in it.

For codebase questions, use `graphify def NAME`, `graphify callers NAME` or `graphify query "question"` when the local graph is useful. To build or refresh the local code index, run `graphify update .` from the repository root. The generated files are in `graphify-out/`.

## Handoff

Automatically maintain `HANDOFF.md` at the repository root using `.agents/skills/handoff/SKILL.md`. Whenever finishing a substantive task or before committing and pushing changes, update `HANDOFF.md` (overwriting the previous version; Git history keeps prior handoffs) and include `HANDOFF.md` in the commit and push. Strictly redact any secrets, tokens, or personally identifiable information before committing.

## Versioning & Pre-Push Release Policy

Follow `docs/versioning.md` strictly. Before every `git push` to `master`, the AI agent MUST evaluate all unpublished changes since the latest `v*` tag and decide the release version number (`MAJOR.MINOR.PATCH`):

- **MAJOR (`X+1.0.0`)**: Breaking changes — incompatible `.cadris/manifest.sqlite` schema/migration, removal of core features/export formats, major workflow/UI generational overhaul, or raising minimum OS requirements.
- **MINOR (`X.Y+1.0`)**: Backward-compatible new features or notable user-facing upgrades — new workspaces/tools, new formats/AI models/hardware support, significant UX/a11y improvements, or release/updater pipeline capabilities.
- **PATCH (`X.Y.Z+1`)**: Backward-compatible fixes and maintenance — bug fixes, backup/security hardening, performance tuning, dependency security updates, test/CI fixes, or documentation updates.

When bumping the version for push:
1. Synchronize all four version locations (`package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, and `src-tauri/Cargo.lock`) and verify with `.venv/bin/python .agents/skills/cadris-release-check/scripts/check.py`.
2. Add `docs/release-notes/v<version>.md` summarizing new features, fixes, and upgrade notes, and update `docs/task-log.md` and `HANDOFF.md`.
3. Never create or push Git tags manually — `.github/workflows/ci.yml` automatically builds, signs, tags, and publishes the GitHub Release on `master` push.
4. State the chosen version number and its SemVer rationale clearly to the user. Only skip a version bump if the user explicitly requests a non-release push.
