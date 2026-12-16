# Cadris 版本號規範（SemVer）與發布前決策準則

本文件為 Cadris 的正式版本號規範。專案採用語意化版本（Semantic Versioning）**`MAJOR.MINOR.PATCH`**（例如 `1.3.0`），並明訂**每次推送至 `master` 前由 AI 依實際變更內容決定發布版本號**的標準流程。

---

## 一、每一位數代表的更新程度

| 位數 | 名稱 | 更新程度與觸發條件 | 範例 |
|---|---|---|---|
| **第 1 碼（`MAJOR`）** | 主版本（例 `1.x.x` → `2.0.0`） | **破壞性變更或世代改版**：<br>• `.cadris/manifest.sqlite` 結構或資料格式不再向下相容<br>• 移除核心功能或既有匯出／相容格式<br>• 重大介面與工作流程世代重構<br>• 提高最低作業系統或硬體架構需求 | `2.0.0`：全新圖庫資料格式或移除舊版支援 |
| **第 2 碼（`MINOR`）** | 次版本（例 `1.3.x` → `1.4.0`） | **向下相容的新功能或顯著體驗升級**：<br>• 新增功能模組、工作區、交付方式或設定能力<br>• 新增相機格式、AI 模型或硬體控制器支援<br>• 顯著的介面、無障礙、批次工作流或自動更新管線能力提升<br>• 舊版圖庫無須人工遷移即可直接開啟 | `1.1.0` 雙工作區隔離<br>`1.2.0` 啟用簽章更新與自動 Release Notes<br>`1.3.0` 無障礙、完整失敗明細與 IPC 契約檢查 |
| **第 3 碼（`PATCH`）** | 修補版本（例 `1.3.0` → `1.3.1`） | **向下相容的錯誤修正與維護**：<br>• Bug 修復、資料安全與備份邊界條件修補<br>• 效能與記憶體優化（不改動功能介面）<br>• 相依套件安全漏洞修補<br>• 測試修復、CI 微調與文件／文案更正 | `1.1.1` 備份保護與競態修補<br>`1.3.1` 文件重構與版本規範建立 |

---

## 二、AI 每次 `git push` 前的版本號決策流程（強制規則）

每次準備將變更推送至 `origin master` 前，AI **必須**執行以下判定：

1. **盤點未發布變更**：檢視自最新遠端 `v*` 標籤以來的所有提交與本次工作目錄變更。
2. **依最高影響層級決定版本號**：
   - 包含破壞性變更 → **升 `MAJOR`**，後兩碼歸零（`X+1.0.0`）。
   - 無破壞性變更，但包含向下相容的新功能或明顯體驗提升 → **升 `MINOR`**，第 3 碼歸零（`X.Y+1.0`）。
   - 僅包含錯誤修正、安全／效能修補、相依維護、CI 或文件更新 → **升 `PATCH`**（`X.Y.Z+1`）。
   - 若使用者明確指示本次為純本機／非發布暫存提交且不觸發 Release，則維持原版號並明確告知使用者。
3. **同步四處版本檔**（缺一不可，否則 CI `detect` 關卡會失敗）：
   - `package.json`（`"version"`）
   - `src-tauri/tauri.conf.json`（`"version"`）
   - `src-tauri/Cargo.toml`（`[package].version`）
   - `src-tauri/Cargo.lock`（透過 `cargo check --offline --manifest-path src-tauri/Cargo.toml` 同步）
   - 執行 `.venv/bin/python .agents/skills/cadris-release-check/scripts/check.py` 確認四處一致。
4. **補齊發行說明與交接紀錄**：
   - 新增 `docs/release-notes/v<version>.md`，清楚列出「新功能」、「修正項目」與「升級／安裝提醒」。
   - 更新 `docs/task-log.md` 與 `HANDOFF.md`。
5. **禁止手動建立或推送 Git 標籤**：
   - 推送至 `master` 後，[.github/workflows/ci.yml](../.github/workflows/ci.yml) 會自動偵測新版本、執行三平台建置與簽章、產生 `latest.json` 與 `SHA256SUMS.txt`、建立 `v<version>` 標籤並發布 GitHub Release。
6. **於回覆中明示決策依據**：每次推送時，簡要向使用者說明本次選用的版本號與對應層級理由。
