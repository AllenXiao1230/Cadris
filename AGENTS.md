## Graphify

Use the project environment for Graphify. On Windows, run `.\.venv\Scripts\graphify.exe` in place of `graphify` or activate `.\.venv\Scripts\Activate.ps1` first. On macOS and Linux use `.venv/bin/graphify`. If setting up a fresh checkout, create a Python 3.12–3.14 virtual environment at `.venv` and install `graphifyy==0.9.130` in it.

For codebase questions, use `graphify def NAME`, `graphify callers NAME` or `graphify query "question"` when the local graph is useful. To build or refresh the local code index, run `graphify update .` from the repository root. The generated files are in `graphify-out/`.
