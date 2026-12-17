2026-12-17 22:38:42 +0800

本文件反映撰寫當下的狀態。分支、工作目錄、遠端標籤、PR、議題及 CI 可能已變動，操作前請重新確認。

## 最新方向

使用者已選定 Windows 桌機與 MacBook 共用同一顆外接 SSD 輪流審片，未來加入 NAS。詳見[跨裝置審片規劃](docs/portable-review-plan.md)。目前僅完成設計，尚未實作。第一個驗收重點為換機時保留最後一次修改、審片位置及篩選條件。

## 既有工作

此次提交以 v1.4.1 為基準，包含 v1.5.0 備份恢復、更新提醒、測試與規劃文件。Windows 本機自動化驗證已通過。推送 master 後由 CI 自動發行，請依實際提交核對結果。詳見[任務 49](docs/task-log.md)、[恢復設計與壓力測試](docs/ingest-recovery-plan.md)及[發行說明](docs/release-notes/v1.5.0.md)。

更新提醒以模擬回應驗證。跨平台安裝、實體媒體、簽章更新及 SMB 仍待[實機驗收](docs/release-smoke-test.md)。若獲要求推送，先依[版本規範](docs/versioning.md)核對所有未發布變更，並納入本文件。

## Suggested Skills

建議使用 graphify、cadris-native-platform、cadris-backup-integrity、cadris-tauri-contracts、rust-best-practices、vercel-react-best-practices、playwright-interactive。發行與交接使用 cadris-release-check 及 handoff。
