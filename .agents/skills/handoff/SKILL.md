---
name: handoff
description: Compact the current conversation into a handoff document (HANDOFF.md in the repository root) for another agent to pick up, and include it when committing and pushing.
argument-hint: "What will the next session be used for?"
---

Write a handoff document summarising the current conversation so a fresh agent can continue the work. Save it to `HANDOFF.md` at the repository root (overwriting any previous version, since Git history preserves earlier handoffs) — not to an OS temporary directory — and include `HANDOFF.md` whenever committing and pushing changes.

Start the document with the date and time you wrote it, and tell the next agent that every claim was true then but may have moved on: check any state (branches, PRs, issues) before acting on it.

Include a "Suggested Skills" section in the document, naming which skills the next agent should call the Skill tool for.

Do not duplicate content already captured in other artifacts (specs, plans, ADRs, issues, commits, diffs). Reference them by repository-relative path or URL instead.

Because `HANDOFF.md` is committed and pushed to Git, strictly redact any sensitive information: API keys, tokens, passwords, personally identifiable information, and private local paths.

If the user passed arguments, treat them as a description of what the next session will focus on and tailor the doc accordingly.
