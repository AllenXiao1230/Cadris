---
name: cadris-native-platform
description: 檢查或修改 Cadris 的跨平台原生整合（macOS ImageIO/CoreML/xattr、Windows WIC/DirectML/盤符、Linux AppImage/DEB）、exFAT/SMB 檔案系統相容性、MIDI 硬體控制器與 CI 發行管線。
---

# Cadris 跨平台原生與檔案系統相容

Cadris 必須在 macOS (ARM64)、Windows (x64) 與 Linux (amd64) 三平台編譯、測試與打包。修改任何系統 API、檔案落盤或 CI 設定前，依下列清單逐項核對：

## 跨平台不變量

- **條件編譯隔離（`#[cfg]`）**：原生解碼（`core/thumbnails/decode.rs` 的 macOS ImageIO FFI 與 Windows WIC）、原生標籤（`core/sync.rs`）、卸載裝置（`core/ingest/volumes.rs`）、MIDI（`core/midi.rs` 透過 `midir`）與視窗外觀皆須有全平台安全的預設分支；不得在單一平台分支遺漏共享測試或引入未使用的 import（`cargo clippy --all-targets -- -D warnings` 三平台皆需為零警告）。
- **外部磁碟與網路磁碟相容（exFAT / FAT32 / SMB）**（`src-tauri/src/core/paths.rs`、`core/ingest/engine.rs`、`core/copy_picks.rs`）：`tempfile::persist_noclobber` 在 exFAT/FAT32/SMB 上因不支援 hardlink（`link(2)`）會回傳 `ENOTSUP`/`EPERM`/`EINVAL`；一律使用 `persist_temp_path_noclobber` / `persist_named_temp_noclobber`（僅在目標 `symlink_metadata` 為 `NotFound` 時安全回退 `persist`），不可直接呼叫裸 `persist_noclobber` 或覆蓋既有檔案。
- **路徑與符號連結防禦**（`core/paths.rs`、`core/db.rs`、`commands/sessions.rs`）：SQLite 開啟前檢查 `manifest.sqlite` 及其 `-wal`/`-shm`/`-journal` 皆非符號連結；快照與快取目錄皆以 `canonicalize` + `starts_with` 限制於授權根目錄內。
- **CI 密鑰與發行隔離**（`.github/workflows/ci.yml`、`core/updater.rs`）：非發行提交（`should_release != 'true'`）的 macOS 建置不可注入 `APPLE_CERTIFICATE` / `TAURI_SIGNING_PRIVATE_KEY`，僅以 ad-hoc 簽章驗證編譯；僅在版本號更新且 push 至 `master` 時產生簽章安裝包、`*.sig` 與 `latest.json`。

## 驗證方式

本機必跑 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 與 `.venv/bin/python .agents/skills/cadris-release-check/scripts/check.py`；跨平台實機項目（Windows WIC/NSIS、Linux AppImage/DEB、實體 exFAT 記憶卡）於報告明確標示已本機驗證與待 CI／實機確認的範圍。
