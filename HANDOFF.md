2026-12-20 19:31:00+08:00

以下狀態只反映撰寫時間。接手前請重新核對工作目錄、分支、標籤、PR、議題、CI 與 GitHub Release。

## 目前進度

v1.7.1 已發布並核對附件與更新簽章。本次在 master 完成 v1.8.0 客戶交付流程，準備提交發布。見[工作流程](docs/v1.8.0-client-delivery.md)、[任務 54](docs/task-log.md)、[架構](docs/architecture.md)及[發行說明](docs/release-notes/v1.8.0.md)。

## 接手核對

- 以實際推送 SHA 查詢 CI & Release，核對三平台建置、公開附件和三份更新簽章。依[版本規範](docs/versioning.md)交給 CI 建立標籤。
- 下次實機驗收按[檢查表](docs/release-smoke-test.md)執行，尤其要測外接 SSD 跨機交接、暫停續作、恢復前的目標核對和復原衝突。建置成功與附件雜湊無法取代安裝後驗收。
- 目前支援本機與直連 SSD。未來 NAS 需分離媒體與狀態服務，保留單一寫入者。留意 chrono 與 fxhash 停止維護警告。

## Suggested Skills

- 發行與跨平台核對使用 cadris-release-check、cadris-native-platform。
- 交付與圖庫使用 cadris-backup-integrity、cadris-metadata-color、cadris-tauri-contracts、rust-best-practices。
- 介面驗收使用 impeccable、playwright-interactive，提交前依 handoff 更新本文件。
