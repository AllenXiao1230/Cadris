2026-12-18 02:13:40+08:00

本文件記錄撰寫當時的狀態，後續可能已有變化。操作前請重新確認分支、工作目錄、遠端標籤、PR、議題與 CI。

## 版本狀態

- master 已推送 1d3978b。遠端 v1.5.0 標籤指向該提交。[三平台 CI](https://github.com/AllenXiao1230/Cadris/actions/runs/50078184394) 和[發行](https://github.com/AllenXiao1230/Cadris/releases/tag/v1.5.0)均成功，附件核對範圍見[任務 50](docs/task-log.md)。
- 本次提交以 v1.5.0 為基準，包含 v1.6.0 外接 SSD 可攜式圖庫、升級保護、前後端測試及發行文件。推送 master 會自動觸發 GitHub Actions。請依本次提交 SHA 核對三平台 CI、標籤與發行結果。
- 設計與限制見[跨裝置審片規劃](docs/portable-review-plan.md)、[架構](docs/architecture.md)及[發行說明](docs/release-notes/v1.6.0.md)。使用者優先採用 Windows 與 MacBook 輪流連接同一顆 SSD。NAS 是未來階段。
- 本版包含 SQLite v16 升級。只使用可丟棄的舊版圖庫測試，兩端程式都要更新。仍待[實機驗收](docs/release-smoke-test.md)，包括實體 exFAT SSD、跨平台換機、磁碟安全退出及安裝更新。後續推送請依[版本規範](docs/versioning.md)重新審核差異及版本。

## Suggested Skills

建議使用 graphify、cadris-native-platform、cadris-tauri-contracts、rust-best-practices、vercel-react-best-practices、playwright-interactive 和 cadris-backup-integrity。發行與下一次交接使用 cadris-release-check 及 handoff。
