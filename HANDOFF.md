2026-12-18 13:48:30+08:00

本文件只反映撰寫當時的狀態。接手前請重新核對工作目錄、分支、標籤、PR、議題、CI 與 GitHub Release。

## 目前進度

已依 [v1.7.0 完整檢查](docs/v1.7.0-project-review.md)處理 24 項問題，準備從 master 提交 v1.7.1。版本判斷與測試見 [任務 53](docs/task-log.md)，細節見[修復對照](docs/v1.7.1-verification.md)及[發行說明](docs/release-notes/v1.7.1.md)。

## 接手核對

- 以推送的提交 SHA 查閱 CI & Release 工作流程，依 [版本規範](docs/versioning.md)由 CI 建立標籤。發布後可按 [實機檢查表](docs/release-smoke-test.md)驗證附件、更新與跨裝置流程。
- 關注 macOS Finder、原生 WebKit、不同縮放倍率、實體 SSD 與讀卡機。Windows 本機的瀏覽器與暫存檔測試範圍見修復對照。
- 留意 RustSec 對 chrono 和 fxhash 的維護警告。後者經 tokenizers 間接引入。

## Suggested Skills

- 發行與安裝檔核對使用 cadris-release-check、cadris-native-platform。
- 圖庫交接、備份及交付驗證使用 cadris-backup-integrity、cadris-metadata-color、cadris-tauri-contracts。
- 跨平台顯示、AI 與介面回歸使用 cadris-loupe-gpu、cadris-image-performance、cadris-offline-ai、playwright-interactive。
- 提交前依 handoff 更新本文件。
