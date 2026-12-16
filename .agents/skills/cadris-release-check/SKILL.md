---
name: cadris-release-check
description: 唯讀核查 Cadris 發行準備、GitHub Actions、版本與遠端標籤、三平台安裝檔、SHA-256 和簽署狀態。適用於發行前檢查及發布後驗收。
---

# Cadris 發行檢查

檢查本身不改版本、推送、建立標籤、重新執行工作流程、發布或更動憑證。分清待發布提交與已公開版本，檢查指定版本時不要以 latest 代替。

## 本機與工作流程

從根目錄以 Python 3.12 以上執行 `python .agents/skills/cadris-release-check/scripts/check.py`。Windows 可用 `.\.venv\Scripts\python.exe`。預設離線核對 package.json、tauri.conf.json、Cargo.toml 與 Cargo.lock 的應用版本。另查 `git status -sb`、`git rev-parse HEAD` 和 `.github/workflows/ci.yml`，標示未提交變更與實際建置提交的差異。

按 CI 的 detect 邏輯判斷是否應發行。master push 遇到新版本會在同一次流程建立標籤與 Release。用 `git ls-remote --tags origin` 比對指定標籤，附註標籤取解參照後的提交。按 SHA 和事件查 GitHub Actions 工作與失敗步驟。區分尚在執行、未觸發、跳過、失敗和未能查詢。

## 公開附件

核對本機版本的已發布附件時加 `--published`。這會連到 Cadris 公開 GitHub Release 串流下載附件計算 SHA-256，不寫入或執行安裝包。腳本按現有命名檢查 macOS ARM64 的 DMG 與 app.tar.gz、Windows x64 的 NSIS 與 MSI、Linux amd64 的 AppImage 與 DEB，核對清單全體檔名與摘要，另比對 API 已提供的 digest。如工作流程已變更先核對預期名稱。若檢查其他版本，依指定標籤唯讀查詢對應附件，保留本機版本檔。網路錯誤記為未驗證。

分別報告附件完整性、系統簽章或公證、更新簽章、安裝後功能。若有 latest.json，依 CI 的平台鍵核對版本、網址、對應 .sig 與實際附件。只有在驗證簽章後才說簽章有效。缺少更新附件時查條件式產生邏輯，避免推斷密鑰狀態。不要顯示機密值。

需要實機驗收時依 `docs/release-smoke-test.md` 使用可丟棄測試圖庫，補查 Linux 兩種封裝和各平台卡片備份。回報版本、SHA、流程連結、逐平台結果、未驗項目與阻礙發行的具體原因。
