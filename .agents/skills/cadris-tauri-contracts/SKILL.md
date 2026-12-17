---
name: cadris-tauri-contracts
description: 比對 Cadris Tauri 2 IPC 命令、事件與前後端型別，審查主副視窗權限或 SQLite manifest 升級時的相容性與回歸測試。
---

# Cadris Tauri 契約

在儲存庫根目錄執行 `node .agents/skills/cadris-tauri-contracts/scripts/check.mjs`。此唯讀工具使用專案 TypeScript，比較 Rust handler、TS invoke 和事件字串，列出 `docs/architecture.md` 漏列名稱。差異或解析失敗會回傳非零，文件提示不阻擋。工具假設單一命令註冊區塊、直接呼叫 invoke/listen，Rust 事件比對僅掃描字面值。遇到別名、動態事件或條件編譯先查實際來源，勿將字串相符視為型別、可達性或權限證明。

依改動選下列路徑：

- **命令**。從 `src-tauri/src/lib.rs` 的 generate_handler 追到 `commands/`、`models.rs` 與領域型別，再比對 `src/lib/tauriApi.ts`、`src/types/` 和呼叫者。排除 Tauri 注入的 State、AppHandle、Window。核對參數大小寫、巢狀 serde 命名、枚舉、缺省和 null（`Option<T>` 對應 TS 可選欄位時加 `#[serde(skip_serializing_if = "Option::is_none")]`）、錯誤結果、超過 JS 安全範圍的整數。用同一組合成 JSON 走 Rust 序列化與前端測試，確認舊資料能讀取。
- **事件**。追發送、監聽、解除監聽及目標視窗。例如 `cadris://ingest-progress` 在 `core/ingest/engine.rs` 與 `src/hooks/useIngest.ts`。測到達順序顛倒、取消後晚到、切工作區和重新掛載。分開驗證進度通知與最終命令回應。
- **視窗**。比對 `src-tauri/capabilities/`、`tauri.conf.json`、`core/secondary.rs` 和 `SecondaryLoupeApp.tsx`。逐項列出 main、secondary-loupe 實際需要的事件、外掛與自訂命令，核對 Rust 對操作範圍的檢查。保留預覽 token、路徑限制與 CSP。
- **圖庫升級**。查 `src-tauri/src/core/db.rs` 的 MANIFEST_SCHEMA_VERSION 和 open_manifest。開啟前須拒絕 `manifest.sqlite` 與 `-wal`/`-shm`/`-journal` 符號連結，並於 `Connection::open` 後立即設定 `busy_timeout`（先於 `PRAGMA user_version` 與 `WAL`）。只用隔離的合成資料庫，測新建、前一版升級、再開、中斷後重試與未知新版。核對 user_version、欄位、索引、旗標、歷程、IPTC、向量和同步佇列，保留 WAL。不要在真實圖庫試升級。

有改動時執行相應 Rust 測試、前端型別檢查與受影響介面的測試。報告列出差異兩端的位置、範例值、確認方式與尚未涵蓋的原生行為。若只要求審查，保留原始程式與資料。
