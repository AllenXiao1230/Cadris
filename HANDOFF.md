# Session Handoff — Cadris

**Written at:** 2026-12-16 14:27 +08:00  
**Notice:** Every claim in this document was true at the timestamp above, but repository, branch, PR, issue, or working-tree state may have moved on. Verify current state (`git status`, `git log`, branch, open PRs/issues) before acting on anything below.

---

## 1. Summary of This Session

- **Requests:**
  1. Benchmark Cadris `v0.10.0` against leading photo culling apps and analyze high-leverage features and tech stack upgrades.
  2. Run `/grill-me`, implement, security-review, and publish `v0.11.0` (Phase 1: AI Culling Brain & Speed Core).
  3. Consolidate GitHub Actions into a single `.github/workflows/ci.yml` (`CI & Release`) so every push triggers strictly 1 workflow run and auto-publishes releases when the version bumps.
  4. Audit and sync all project documentation.
  5. Run `/grill-me` and implement all four Phase 2 (`v0.12.0`) modules (`B1 → B2 → B3 → B4`), run security diff review, verify all test suites, sync docs, and release `v0.12.0`.
- **Completed (`v0.12.0`, Task 34):**
  - **B1 — VIP Person Clustering & Face-Aligned Compare:** Added standalone optional Face ID pack (`immich-app/buffalo_s` `w600k_mbf.onnx`, ~13 MB, pinned commit SHA & BLAKE3 verified). Preserved all 5 SCRFD-10G landmarks in `ai.rs`, added `core/faces.rs` (exact 2D Umeyama 112×112 similarity alignment with bbox-crop fallback for Standard, SQLite Schema v14 `person_clusters` + `face_embeddings` `f16` store, incremental clustering, VIP-aware blink/blur/quality weighting & VIP-first `E` jump), `PeopleDialog.tsx`, VIP badges on `LoupeView`, and side-by-side face alignment mode in `CompareView`.
  - **B2 — Pure-Rust AF Focus Point Overlay & MakerNotes:** Added `core/makernotes.rs` (zero external deps) parsing Fujifilm, Sony, Canon, Nikon MakerNotes + standard EXIF `SubjectArea` with EXIF Orientation `1–8` rotation correction, persisted in Schema v14. Added `A` shortcut + vector AF overlay synced to Loupe zoom/1:1 and focus mode / shutter count / film simulation in the EXIF rail.
  - **B3 — IPTC Keywords, Code Replacement & Offline Auto-Tags:** Extended `decisions` (`keywords_json`, `iptc_json`) and `export.rs` `quick-xml` XMP merging/importing (`dc:subject`, `lr:hierarchicalSubject`, `dc:creator`, `dc:rights`, `photoshop:City`/`Country`, optional named-people inclusion), added `codeReplacement.ts` (`\code\` expansion in Loupe notes/keywords & `IptcDialog.tsx`), and added SigLIP 2 zero-shot offline auto-tagging (`suggest_semantic_tags`).
  - **B4 — Cross-Platform Hardware Controllers (Gamepad + Native MIDI):** Added Web Gamepad API support in `useHardwareController.ts` (8BitDo Micro / Joy-Con / Xbox / DualSense presets, repeat, analog stick 1:1 panning) and native Rust `midir` (`core/midi.rs`, gated to macOS CoreMIDI / Windows WinMM so Linux CI adds zero ALSA deps) with interactive recording in `SettingsPage`.
  - **Security Diff Review & Verification:** Hardened `parseCodeReplacementTable` with `Object.create(null)` (CWE-1321), control-char & count bounds in `faces.rs`/`semantic.rs`/`export.rs`, and array guards for unmocked IPC responses. All gates passed: `pnpm audit:dependencies` (0), `pnpm test:contrast` (64/64), `pnpm build`, Vitest (41/41), Playwright E2E (53/53), `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings), `cargo test` (53/53 + live `w600k_mbf.onnx` inference).

---

## 2. Repository & Workspace State (as of 2026-12-16 14:27 +08:00)

- **Branch:** `master`
- **Target Release:** `v0.12.0` (auto-built, tagged, and published via single unified `.github/workflows/ci.yml` on push to `master`)
- **SQLite Schema:** `v14`

---

## 3. Reference Artifacts (Do Not Duplicate — Read Directly)

- **Product & architecture docs:** `README.md`, `docs/product.md`, `docs/architecture.md`, `docs/release-smoke-test.md`, `docs/performance-ui-review.md`, `docs/task-log.md`
- **Project agent rules (Graphify & Handoff):** `AGENTS.md`
- **Unified CI & release workflow:** `.github/workflows/ci.yml`
- **Releases:** https://github.com/AllenXiao1230/Cadris/releases

---

## 4. Likely Next Steps

1. Verify `CI & Release` single GitHub Actions run publishes `v0.12.0` cleanly with macOS & Windows installers + `SHA256SUMS.txt`.
2. Run real-device macOS/Windows smoke tests on `v0.12.0` (`docs/release-smoke-test.md`: Face ID VIP clustering, AF focus points on real Sony/Canon/Nikon/Fuji RAWs, IPTC/Code Replacement, Gamepad & MIDI controllers).
3. Plan Phase 3 (`v1.0.0`): WebGPU Loupe renderer (GPU diagnostics + ISO 21496-1 HDR), `rawler` true RAW histogram & ±EV / Shadow Boost, `jxl-oxide` + AVIF support, dual-destination memory card Ingest + Live Ingest, official code signing/notarization & `tauri-plugin-updater`.

---

## 5. Suggested Skills

Invoke the Skill tool (read `SKILL.md`) for the following project-installed skills as relevant:

- **`handoff`** (`.agents/skills/handoff/SKILL.md`) — Automatically update `HANDOFF.md` before finishing a task or committing/pushing.
- **`security-audit`** (`.agents/skills/security-audit/SKILL.md`) — Diff review or full security review on future changes.
- **`graphify`** (`.agents/skills/graphify/SKILL.md`) — Query `graphify-out/` before broad codebase searches (see `AGENTS.md`).
- **`impeccable`** (`.agents/skills/impeccable/SKILL.md`) — Product UI/UX review and polish.
- **`ponytail`** (`.agents/skills/ponytail/SKILL.md`) — Minimal, focused code changes without over-engineering.
