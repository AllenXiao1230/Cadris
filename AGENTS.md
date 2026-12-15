## Graphify

Use the project environment for Graphify. On Windows, run `.\.venv\Scripts\graphify.exe` in place of `graphify` or activate `.\.venv\Scripts\Activate.ps1` first. On macOS and Linux use `.venv/bin/graphify`. If setting up a fresh checkout, create a Python 3.12–3.14 virtual environment at `.venv` and install `graphifyy==0.9.130` in it.

For codebase questions, use `graphify def NAME`, `graphify callers NAME` or `graphify query "question"` when the local graph is useful. To build or refresh the local code index, run `graphify update .` from the repository root. The generated files are in `graphify-out/`.

## Handoff

Automatically maintain `HANDOFF.md` at the repository root using `.agents/skills/handoff/SKILL.md`. Whenever finishing a substantive task or before committing and pushing changes, update `HANDOFF.md` (overwriting the previous version; Git history keeps prior handoffs) and include `HANDOFF.md` in the commit and push. Strictly redact any secrets, tokens, or personally identifiable information before committing.
