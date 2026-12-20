# Cadris 任務完成紀錄

本文件記錄每次完成的功能開發、介面改造、效能優化、問題修復與建置交付，方便追蹤專案演進與驗證結果。

---

## 2026-12-21

### 任務 55　v1.9.0 外接 SSD 交接與備份復查

- 基準為遠端 v1.8.0（5df97b8）。完成[四階段規劃](v1.9.0-portable-handoff.md)中的交接摘要、XMP 待辦與原生差異、批次復查和確認補缺。沿用 schema 16 和本機單一寫入鎖，新增相容的輔助表及本機完成清單。屬於向下相容的新功能，依 MINOR 規則升至 [v1.9.0](release-notes/v1.9.0.md)。
- 修改前在 Windows 驗證 Rust 120 項、Vitest 70 項、Chromium 與 WebKit 各 79 項。另跑 3 組壓測，兩輪雙卡各 10,000 檔，含獨立核對約 127.2 秒及 151.7 秒，冷啟約 3.94 秒。新增失敗測試重現換掛載點後找不到 XMP 待辦，另發現未變更內容重試仍會寫入，兩者均已修正。
- 修改後 Windows 本機 Rust 125 項、Vitest 73 項、Chromium 和 WebKit 各 82 項通過。另跑 3 組壓測，兩輪約 120.7 秒及 128.9 秒，冷啟約 4.92 秒。首輪含副碟完整復查、刪兩檔、重驗及補缺約 7.64 秒，新增有效負載 4,228 位元組，回讀後 10,000 檔相符。整組測試程序觀測峰值工作集約 489 MiB。以上為合成資料的單次量測，並行測試與檔案快取會影響時間。
- 覆蓋兩批重開、排除範圍、殘留快照去重、同尺寸同時間內容衝突、預覽後換碟及插入同名檔、空白新副本、外部清單唯讀、交付副本、取消、交接寫入失敗回滾、欄位缺失、延遲回應、已同步重試零寫入及 960 × 640 操作。
- 版本、建置、格式、Clippy、主題對比、Tauri 契約（105 個指令、13 個事件、97 組參數）及相依稽核通過。WebKit 並行測試曾出現玻璃特效著色器編譯警告，單一工作程序重跑相關 7 項皆通過，未重現該警告。RustSec 仍列出 chrono 和 fxhash 兩項停止維護警告，稽核未提供可直接升級的修復版本。
- 本機用暫存目錄模擬換碟與交接，瀏覽器透過 Tauri 測試替身驗證介面。寫入失敗使用 SQLite 故障注入。macOS Finder、實體 exFAT SSD、MacBook 跨機、磁碟滿及實體讀卡機待依[實機清單](release-smoke-test.md)驗收。NAS 唯讀媒體是後續擴充方向，未開啟網路圖庫寫入。

## 2026-12-20

### 任務 54　v1.8.0 客戶交付工作流程

- 遠端基準 v1.7.1。新增按挑片包比較及篩選、逐張或批次採用及復原、交付紀錄與精選補傳、挑片包續作與重新輸出。沿用 schema 16、單一寫入鎖及照片識別碼，依 MINOR 規則升至 v1.8.0。見[規劃與驗收](v1.8.0-client-delivery.md)及[發行說明](release-notes/v1.8.0.md)。
- Rust 一般測試 120 項通過。額外 3 項壓力及冷啟案例通過，兩輪各 10,000 個合成檔案，恢復情境約 113 秒，一般情境約 129 秒，冷啟探針約 4.4 秒。測試涵蓋換掛載點、已完成副本遭改動、暫停、非正常中斷、損壞預覽、重做與回覆復原衝突。
- Vitest 70 項通過。Chromium 78 項與另跑的離線頁面測試 1 項通過。WebKit 重跑 79 項全數通過。啟動更新測試改為等候檢查送出後再確認未簽署客戶端的下載入口，Chromium 更新流程 4 項亦已複測。
- 版本建置、主題對比、Tauri 契約（100 個指令、12 個事件、92 組參數）、格式、Clippy 與前後端相依稽核通過。RustSec 保留 chrono 和 fxhash 的停止維護警告。介面檢查唯一警告來自既有的單元測試替身。
- 瀏覽器測試模擬 Tauri。實體 SSD 跨機輪用、作業系統簽署與安裝後行為依[實機檢查表](release-smoke-test.md)另行核對。

## 2026-12-18

### 任務 53　v1.7.1 全專案檢查修復與發行提交

- 以遠端 v1.7.0 為基準，按[原檢查報告](v1.7.0-project-review.md)逐項處理 24 個問題與風險。涵蓋挑片包隔離、客戶回覆、批次復原、備註、同步與交接、備份、雙螢幕及 AI 索引。詳見[修復與驗證對照](v1.7.1-verification.md)和[發行說明](release-notes/v1.7.1.md)。
- 本次修復既有工作流程並加強資料保護。圖庫新增輔助資料表，沿用 schema 16、原有匯出格式與最低系統需求，採用 PATCH 版本 v1.7.1。
- 本機通過 Rust 116 項一般測試，另跑 3 項壓力與冷啟測試。Vitest 67 項、Chromium 75 項、WebKit 75 項全數通過。前端建置、主題對比、Tauri 契約（93 個指令、12 個事件、85 組參數）、Rust 格式與 Clippy 均通過。
- 前端正式相依套件稽核通過。RustSec 仍有 chrono 與 fxhash 兩項停止維護警告。介面掃描唯一警告來自 LoupeView.test.tsx 使用的測試替身。升版後確認四處版本一致，前端建置、cargo check 與格式檢查通過。三平台打包與發布由 master 推送後的工作流程執行。

### 任務 52　v1.7.0 已審項目同步與發行提交

- 以遠端 v1.6.0 為基準，新增向下相容的交付方式，依 MINOR 規則升至 v1.7.0。使用方式與升級提醒見[發行說明](release-notes/v1.7.0.md)。
- Windows 依旗標建立捷徑，重複同步只清理內容符合紀錄的過期捷徑。macOS 合併 Finder 旗標、星等及色標。同步前顯示全圖庫保留及淘汰數，完成後列出結果及失敗項目。
- 功能驗證通過 Rust 105 項（另 3 項忽略）、Vitest 67 項、Chromium 71 項及 WebKit 同步流程 3 項。升版後確認四處版本一致、前端建置、Vitest、主題對比、Tauri 契約、Cargo 檢查、格式與 Clippy 通過。

### 任務 51　v1.6.0 發行提交

- 遠端基準為 v1.5.0。可攜式圖庫支援舊圖庫自動遷移，新增跨裝置審片及交接功能，依 MINOR 規則採用 v1.6.0。
- 提交前確認四處版本一致、Rust 格式與 Tauri 指令契約通過。推送 master 後由 GitHub Actions 建置及發布，發行結果以該提交的工作流程為準。

### 任務 50　發布 v1.5.0 及開發外接 SSD 可攜式圖庫（v1.6.0）

- 已推送 v1.5.0 至 master（`1d3978b`）。[三平台 CI](https://github.com/AllenXiao1230/Cadris/actions/runs/50078184394) 與[正式發行](https://github.com/AllenXiao1230/Cadris/releases/tag/v1.5.0)成功。10 個清單項目通過 SHA-256 比對，三平台更新清單的版本、網址及簽章檔對應一致。未執行實機安裝與密碼學簽章驗證。
- 依[跨裝置審片規劃](portable-review-plan.md)實作直接連接 SSD 的圖庫交接。增加圖庫寫入鎖、背景工作收尾、裝置目錄身分檢查、工作階段畫面還原及下一張未審定位。資料庫升級前保留一致性備份。
- v1.6.0 為新增功能的 MINOR 版本，本機四處版號已同步，既有圖庫可遷移。兩台電腦都需更新，升級後舊版程式會拒絕開啟新版圖庫。詳見[發行說明](release-notes/v1.6.0.md)。
- Windows 本機驗證通過 Rust 101 項（3 項選跑測試未在此版本重跑）、Vitest 67 項、Chromium 68 項、WebKit 重點流程 15 項。通過 cargo fmt、Clippy、正式前端建置、89 個指令與 12 個事件契約、主題對比。Rust 使用隔離測試目錄與跨程序鎖，瀏覽器測試模擬 Tauri 回應。
- NAS 階段保留媒體根目錄與狀態位置的分離設計。網路圖庫服務尚未實作，實體 SSD 的跨平台交接依[實機清單](release-smoke-test.md)驗收。

## 2026-12-17

### 任務 49　中斷恢復、安全續傳與啟動更新提醒（v1.5.0 本機實作）

- 依[下一步規劃](next-steps.md)先做 v1.4.1 合成雙卡萬檔壓測，再修正連拍命名、批次補傳與紀錄寫入。比較數據、測試條件與限制見[恢復規劃與驗收](ingest-recovery-plan.md)。
- 在本機保存計畫與進度，重新開啟後可分別檢查主副目的地，確認後只補缺檔。新增跨程序、漏記提交、換卡、衝突、容量、取消與損壞快照測試。
- 啟動時背景查詢正式版，偵測到新版才顯示提醒。安裝沿用簽章更新流程，由使用者確認。離線及沒有新版時均不打斷工作。
- Windows 本機通過 Rust 94 項、另跑的萬檔壓測與冷縮圖探針、Vitest 64 項、Chromium 64 項及 WebKit 重點流程 10 項。另通過正式前端建置、格式與 Clippy、指令契約及主題對比。瀏覽器操作採用模擬 Tauri 回應。
- 依向下相容的新功能規則同步四處版本至 [v1.5.0](release-notes/v1.5.0.md)。實體媒體與跨平台安裝驗收見[實機清單](release-smoke-test.md)。

### 任務 48　雙欄備份、退卡與 XMP 資料保護修正（v1.4.1）

- 依 [v1.4.0 複查報告](v1.4.0-project-review.md) 修復配對勾選、校時、預覽數量、雙寫容量與縮圖佇列問題，並統一備份、補傳、建立資料夾與退卡的互斥操作。
- 退卡前比對來源清單，補傳時更新每個目的地的帳本。保留無法安全讀取的帳本與既有 XMP，逐層驗證目的地子目錄。
- Windows 本機回歸通過 86 項 Rust 測試及另跑的冷縮圖探針、63 項 Vitest、60 項 Chromium 和 6 項 WebKit 測試。實體裝置與外接媒體項目見 [實機清單](release-smoke-test.md)。
- 本次僅含相容性修正，依 PATCH 規則升至 [v1.4.1](release-notes/v1.4.1.md)。

### 任務 47　雙欄 Finder 備份工作區與 macOS 非發行 CI 修正（v1.4.0）

- 修復 macOS 非發行推送建置與測試 DMG 上傳條件，PR 和非發行手動建置仍只編譯。
- 完成 [雙欄規劃](ingest-dual-pane-plan.md) 的後端篩選與退卡保護、前端目錄合併、雙欄工作區、規則與結果抽屜、端對端測試。見 [發行說明](release-notes/v1.4.0.md)。
- 本機 Windows 驗證通過 Rust 80 項與另跑的大圖並行解碼 1 項、前端 61 項、Chromium 59 項及 WebKit 雙欄流程。另通過格式、Clippy、正式前端建置、指令契約、主題對比與前端正式依賴稽核。裝置與退卡使用模擬資料，實體媒體驗收另列於 [實機清單](release-smoke-test.md)。

### 任務 46　全專案 Skill 稽核修復、回歸測試與 4 項領域新 Skill（v1.3.4）

- **P0 關鍵缺陷修復**：
  - `src-tauri/src/core/paths.rs`、`core/ingest/engine.rs`、`core/copy_picks.rs`：實作 `persist_temp_path_noclobber` / `persist_named_temp_noclobber` 以支援 exFAT/FAT32/SMB 安全落盤且絕不覆寫既有檔或符號連結；修復雙寫中途取消記錄遺失、重試過期 `warnings` 鎖死安全退卡、重試中途取消鎖死再重試，以及 `next_suffixed_path` 符號連結與 `renamed` 計數。
  - `src-tauri/src/core/thumbnails/decode.rs`、`core/raw_engine.rs`：排除 `RAW_EXTENSIONS` 進入 `create_rust_thumbnail`（避免 TIFF-RAW 誤解碼 IFD0 縮圖為 `Original`），原生 `Original` 預算改為 256 MiB，並讓 `ImagePermit` 保護 JXL/rawler 寫檔完成。
  - `src-tauri/src/core/thumbnails/raw_preview.rs`、`core/scan.rs`、`core/ingest/planner.rs`：改為 seek 式與有界 2 MiB EXIF 讀取（支援 TIFF-RAW、Canon CR3 `CMT1`、Fujifilm RAF）。
- **P1 安全、契約、CI 與前端無障礙／效能**：
  - 強化 SQLite `manifest.sqlite` 與 `-wal`/`-shm`/`-journal` 符號連結防護與 `busy_timeout` 順序、`.cadris/snapshots` 邊界檢查、CI 非發行 macOS 建置密鑰隔離、JSON 匯入 `iptc`/`note` 淨化、人臉模型下載併發鎖與位元組校驗、`Option<T>` 序列化省略 `null`、背景縮圖清理同步逐出 `PreviewState`，以及修復 macOS Python 3.14 執行 `check.py --published` 的 SSL 憑證回退。
  - 修正 `GpuLoupeCanvas` 暫態停用、`SecondaryLoupeApp` 初次同步競態、彈窗 `data-glass-host=""` 與次要按鈕樣式、`SettingsPage` radiogroup 鍵盤操作、`IngestWorkspace` 無障礙語意、彈窗開啟時 Loupe 搶焦點，並平行化多項批次 IPC。
- **新 Skill 與知識圖譜**：新增 `cadris-metadata-color`、`cadris-offline-ai`、`cadris-loupe-gpu`、`cadris-native-platform` 四項領域 Skill，深化 `cadris-tauri-contracts`，並以 `.venv/bin/graphify update .` 重建圖譜。
- **驗證**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（77 passed，含 4 項新回歸測試）、`pnpm test:contracts`（80/80 命令、12/12 事件、72 參數契約）、`pnpm test:contrast`、`pnpm test`（58/58）、`pnpm build` 與 `cadris-release-check` 全數通過；依 `docs/versioning.md` 升版至 `1.3.4`（`PATCH`）並新增 `docs/release-notes/v1.3.4.md`。

### 任務 45　單張檢視（Loupe）縮放倍率上限調整為 200%（v1.3.3）

- 於 `src/lib/constants.ts` 新增 `LOUPE_MAX_ACTUAL_SCALE = 2`，並在 `src/lib/loupe.ts` 的 `measureLoupe()` 依當前 `fit` 動態計算 `maxScale = 2 / fit`（對應原始 1:1 像素的 200% 上限），同時維持 1:1 原像素檢視（100%）不變。
- 更新 `src/hooks/useViewportPanZoom.ts`、`src/components/review/LoupeView.tsx`、`src/App.tsx` 與 `src/components/layout/BottomDock.tsx`，讓滑鼠滾輪、滑桿（`step="0.01"`）、加減按鈕與視窗縮放事件皆收斂於 200% 內，並於到達上下限時停用對應按鈕。
- 新增 `src/lib/loupe.test.ts`，`pnpm test`（58/58）、`pnpm test:contracts`（72 組）與 `pnpm build` 全數通過。
- 依 `docs/versioning.md` 判定為 `PATCH` 體驗修正，同步升版至 `1.3.3` 並新增 `docs/release-notes/v1.3.3.md`。

### 任務 44　修復縮圖 Rayon work-stealing 巢狀鎖死與協定小圖阻塞（v1.3.2）

- 透過實機執行緒取樣定位 `v1.3.0`/`v1.3.1` 所有圖片卡在灰底載入畫面的死鎖成因：`thumbnail_for` 執行於 Rayon `THUMBNAIL_POOL.install()` 中，當 `rawler`／`jxl-oxide` 持有 `ImagePermit` 並觸發 Rayon 並行時，work-stealing 將另一筆 `thumbnail_for` 竊取至同一條執行緒並重入 `image_budget::reserve()`，與等待預算的執行緒形成永久死鎖，進而將全部 `cadris-protocol` 執行緒一併擋死。
- 將 `src-tauri/src/core/thumbnails/mod.rs`、`src-tauri/src/commands/library.rs` 與 `src-tauri/src/core/scan.rs` 改為非 work-stealing 的併發控制（`ThumbnailConcurrencyLimiter` 與 `std::thread::scope` 專用 OS 執行緒），徹底杜絕同執行緒巢狀重入。
- 調整 `src-tauri/src/core/protocol.rs`，讓 `<= 4 MiB` 的小型快取縮圖與 206 影片分段略過重型解碼記憶體預算，避免大圖解碼阻塞已快取圖片回傳。
- 新增 `thumbnail_slot_does_not_deadlock_when_worker_uses_rayon_while_holding_image_budget` 與 `small_cached_preview_bypasses_saturated_image_budget` 兩項回歸測試；Rust（`fmt`／`clippy`／73 項單元測試）與前端（72 組 IPC 契約／56 項 Vitest／`pnpm build`）全數通過。
- 依 `docs/versioning.md` 判定為 `PATCH` 關鍵缺陷修補，同步升版至 `1.3.2` 並新增 `docs/release-notes/v1.3.2.md`。

### 任務 43　GitHub Actions 與三平台 Release 建置加速（v1.3.1）

- 將 `src-tauri/Cargo.toml` 的 `[profile.release]` 改為 `lto = "thin"` 與 `codegen-units = 4`，加快三平台多核連結建置速度。
- 最佳化 `.github/workflows/ci.yml`：`desktop-build` 與 `frontend`／`rust`（精簡為 `cargo fmt`）／`security` 同步並行，由 `publish` 統一把關所有檢查通過才發布；新增 Playwright Chromium／WebKit `actions/cache` 快取，以及純文件變更的 `paths-ignore`。
- 依 `docs/versioning.md` 判定為 `PATCH` 維護優化，同步升版至 `1.3.1` 並新增 `docs/release-notes/v1.3.1.md`。

### 任務 42　無障礙、交付明細、IPC 參數契約、E2E 拆分與文件對齊（v1.3.0）

- **介面與無障礙細節**：為 `CommandPalette.tsx` 補齊 `role="combobox"`、`aria-controls` 與 `aria-activedescendant` 並擴充 `CommandPalette.test.tsx`；為 `CopyPicksDialog.tsx` 加入可展開完整失敗清單與一鍵複製按鈕並新增 `CopyPicksDialog.test.tsx`；於 `SettingsPage.tsx` 釐清同目錄 `.xmp` 合併與獨立 `Cadris XMP/` 匯出差異。
- **契約檢查與測試架構**：升級 `.agents/skills/cadris-tauri-contracts/scripts/check.mjs` 自動驗證 Rust `#[tauri::command]` 參數（snake_case → camelCase）與 `src/lib/tauriApi.ts` payload 鍵名（72 組命令），新增 `pnpm test:contracts` 並接入 `.github/workflows/ci.yml`；將 E2E 模擬抽離為 `e2e/mockTauri.ts`、拆出 `e2e/ingest.spec.ts`，並修正 macOS 多選修飾鍵相容性。
- **文件與版本規範**：同步 `README.md` 殘留的 `Schema v13`/`v14` 與 `v1.0.0` 舊敘述，補齊 SemVer 版本號規範；同步升版至 `1.3.0` 並新增 `docs/release-notes/v1.3.0.md`。

### 任務 41　啟用 Tauri 簽章更新管線、結構化 Release Notes 與發布 v1.2.0

- 配置 GitHub Actions Updater 簽章金鑰 Secrets，修正 `.github/workflows/ci.yml` 在無密碼私鑰環境下未輸出 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` 空字串導致簽章阻塞的問題。
- 升級 `.github/workflows/ci.yml` `publish` 工作：自動產生結構化中文 Release Notes（優先讀取 `docs/release-notes/<tag>.md`，無自訂檔時自動依前一個 `v*` 標籤後的 commit 分類為新功能／修正項目／最佳化與重構／其他更新），並同步寫入 GitHub Release 與 `latest.json`。
- 更新 `.agents/skills/cadris-release-check/scripts/check.py`，支援啟用更新簽章後的 macOS `Cadris.app.tar.gz` 檔名，並自動驗證 `latest.json` 版本、下載網址與對應 `.sig` 簽章一致。
- 補齊 macOS Apple M4（16 GB RAM）release 冷縮圖基準（`cold_gallery_memory_probe` 3 次中位數 `120.79 ms`、Max RSS `470.78 MiB`、Peak Memory Footprint `462.06 MiB`），並同步升版至 `1.2.0` 與新增 `docs/release-notes/v1.2.0.md`。

## 2026-12-16

### 任務 40　準備 v1.1.1 發行

- 同步前端、Tauri 與 Cargo 版本。沿用 master 推送觸發的 CI，標籤、安裝包與校驗清單由工作流程產生。
- 納入四個 Cadris 專屬技能與三個外部技能。外部來源版本見 `.agents/skill-sources.json`。

### 任務 39　備份完整性、工作區切換及圖庫升級修正（v1.1.1）

- 使用專案 13 個技能複核，詳見 [原始發現與修復後複核](project-review-2026-12-16.md)。兩項原本可重現的錯誤略過已納入 Rust 回歸。
- 完整雜湊、回讀結果、補傳、取消、同名檔保護、換卡與帳本錯誤處理已調整。掃描會讀完整檔案，請用實體測試卡量測。
- 同步更新介面、資料庫交易、Tauri 視窗限制和文件。原始 v1.1.0 公開附件保持不變。

### 任務 38　將「選片」與「備份」隔離為雙獨立全頁工作區並升版發佈（`v1.1.0`）

- **頂端 Liquid Glass 雙段工作區切換器**：於 `AppHeader.tsx` Logo 右側新增固定式雙段膠囊 `[ 選片 | 備份 ]`（切換時位置紋絲不動），預設啟動進入「選片」工作區；當記憶卡備份於背景進行時，「備份」分頁即時顯示動態狀態點與百分比徽章，點擊可隨時切回監看進度。
- **全頁隔離式記憶卡備份工作台**：將原彈窗 `IngestDialog.tsx` 升級重構為全視窗滿版 `IngestWorkspace.tsx`，移除遮罩與 `1080px` 寬度限制，消除側欄巢狀外框並放大即時改名預覽空間；切至「備份」時，頂端選片選單、篩選列、進度條、圖庫網格與底部選片 Dock 完全退場隔離，僅保留偵測記憶卡狀態與重新偵測按鈕。
- **互動、快捷鍵與硬體徹底隔離**：於 `App.tsx`、`useIngest.ts`、`usePhotoKeyboard.ts` 與 `useCommandPaletteItems.ts` 導入 `Workspace = "cull" | "ingest"` 狀態，新增全域 `Ctrl/⌘ + 1`（選片）與 `Ctrl/⌘ + 2`（備份，保留 `Ctrl/⌘ + I` 別名）及命令面板「工作區」群組切換；停留於「備份」時完全鎖定選片快捷鍵（`Z/X/U`、`0–5`、`Space`、`C` 等）、硬體控制器（Gamepad／MIDI）與圖庫拖放開啟，切回「選片」時原有圖庫、篩選與檢視位置 100% 保留不重掃。
- **三平台 CI & Release 修正**：對齊 `package.json`／`pnpm-lock.yaml` 中的 `@tauri-apps/api`（`2.13.0`）與 `@tauri-apps/plugin-dialog`（`2.9.0`）以匹配 Rust `Cargo.lock`（`tauri 2.13.1`／`tauri-plugin-dialog 2.9.0`）；修正 `.github/workflows/ci.yml` 中 macOS Bash 3.2 在 `set -u` 下展開空 `EXTRA_ARGS` 陣列的錯誤；將 `linux-x64` 建置映像由 `ubuntu-22.04` 升級至 `ubuntu-24.04`（搭配 `libfuse2t64`、`xdg-utils` 與 `NO_STRIP: true`）以滿足 `ort-sys 2.0.0-rc.15` 所需 GLIBC 2.38+。
- **實機多視口驗證與測試**：以桌面（`1440×900`）與窄版（`390×760`）實機截圖檢視並修補切換鍵 hover 覆寫、雙欄下拉對齊與窄版捲動佈局；新增 Playwright 工作區隔離 E2E 測試，`pnpm audit:dependencies` 0 漏洞、`pnpm test:contrast` `64/64`、`impeccable detect` `0` 項目、`pnpm build` 0 錯誤、Vitest `54/54`、Playwright E2E `57/57`、`cargo fmt`／`cargo clippy` 0 警告、`cargo test` `66/66` 與本機 `pnpm tauri build --no-bundle` 全數通過。

### 任務 37　依據 `design-taste-frontend`（tasteskill 2.5.1）全介面實機檢視與精修

- **實機多視口檢視**：以 Chromium 實機擷取桌面版（`1440×900`）與窄版行動視口（`390×760`）涵蓋啟動空白頁、圖庫與篩選列、進階篩選、單張 WebGL2 GPU＋真 RAW 側欄、客戶挑片包彈窗與設定頁等 8 組前後對照畫面，逐一盤點並一次收斂 6 項介面缺陷。
- **視覺階層、彈窗系統與微互動精修**：
  - 修正空白啟動頁 `.empty-actions` 彈性拉伸與邊距錯位，使「開啟照片資料夾」與「多卡匯入工作台」雙膠囊按鈕等高（`46px`）並居中對齊。
  - 為 `ProofingPackDialog.tsx` 補上 `<GlassLayer optics={GLASS_DIALOG_OPTICS} />` 液態玻璃底層、圓形 SVG 關閉按鈕（`<Icon name="close" />`）與第 5 欄滿寬排版（`.proofing-field-full`），並於 `src/styles/App.css` 補齊共用 `.modal-header .icon-button` 與 `.modal-actions button`／`.primary-action` 膠囊樣式，取代未樣式化原生按鈕。
  - 將側欄既有 `aside label` 樣式收斂為 `aside .loupe-decision-pill`，根除 GPU 曝光滑桿與自動歸零勾選框外圈多餘膠囊邊框；將「真 RAW 直方圖」R/G/B 溢位數據改為等寬三欄對齊網格（`.histogram-raw-channels`）。
  - 統一圖庫工具列 `.live-ingest-toggle` 高度（`36px`）與相鄰膠囊一致，並補齊 `LibraryToolbar.tsx` 搜尋佔位文字包含「地點」。
  - 調整 `.shortcut-toast` 定位（桌面置底高於控制列、窄螢幕置頂動態島避開篩選列與多行底部工具列）、改採 `:focus-visible` 消除滑鼠點選單張畫布出現的程式焦點外框，並補上照片卡片 hover 微升（`-2px`）＋內圖平滑縮放（`1.025`）、按鈕觸感回饋、`::selection`／`caret-color` 主題化與 `App.tsx` 設定頁 `Suspense` 載入態（完整遵守 `prefers-reduced-motion: reduce`）。
- **驗證結果**：`pnpm test:contrast` `64/64` 全數通過（零寫死色碼與未定義變數）、`impeccable detect` `0` 項目、`pnpm build` 0 錯誤、Vitest `54/54` 與 Playwright E2E `56/56` 全數通過。

### 任務 36　Phase 3B 生態延伸與三平台正式發行里程碑（`v1.0.0`）

- **C4A：輕量短片（`.mp4`/`.mov`）與 Apple Live Photo（`HEIC+MOV`）HTTP Range 串流**：於 `protocol.rs` 實作 RFC 7233 HTTP `Range`（`206 Partial Content`、`416` 邊界檢查、`Accept-Ranges: bytes`、`Content-Range` 與單段 `4 MiB` 記憶體上限），於 `tauri.conf.json` 補齊 `media-src` CSP；擴充 `paths.rs`／`thumbnails/mod.rs`／`commands/library.rs` 直串影片（零 FFmpeg 依賴，並於 `ingest/planner.rs` 保持影片分類與 `scan.rs` 略過縮圖預熱）；前端 `library.ts` 自動配對同目錄同名 `HEIC`/`JPG` + `MOV` 為 Apple Live Photo，`CachedPhotoImage.tsx` 與 `LoupeView.tsx` 支援短片原生首幀／播映與 **`LIVE`** 互動播映切換。
- **C4B：EXIF GPS 與 100% 離線全球城市篩選**：新增純 Rust `src-tauri/src/core/geo.rs` 解析 EXIF `GPSLatitude`/`GPSLongitude`（含 N/S/E/W 符號、`denom == 0` 與 Null Island `(0,0)` 過濾）並內建全球百餘主要城市與台灣縣市座標庫進行零連網反向地理編碼；SQLite 升級至 **Schema v15**（`gps_lat`、`gps_lon`、`gps_place`）；於 `AdvancedFilters.tsx`、搜尋列與 `LoupeView.tsx` EXIF 欄支援離線地點篩選、「僅含 GPS」開關與座標檢視。
- **C4C：離線浮水印客戶挑片包（HTML → JSON 閉環）**：新增純 Rust `src-tauri/src/core/proofing.rs` 與 `export_proofing_pack` 指令（內建 5×7 像素字型純 Rust 浮水印壓印、純 Rust Base64 編碼、XSS 安全 `<script>` JSON 跳脫、`≤150` 張自動單檔 HTML / `>150` 張自動 `index.html + images/` 目錄包、路徑穿越／副檔名／符號連結防護）與延遲載入 `ProofingPackDialog.tsx`；客戶於任何瀏覽器完全離線挑選、給星與留言並匯出 `.json`，可直接以既有 `import_external_decisions(source: "json")` 回匯 Cadris。
- **C5：`tauri-plugin-updater` 條件式簽章自動更新與官方 Linux 建置**：整合 `tauri-plugin-updater = "2"` 與 `install_app_update` 指令（編譯期注入 `CADRIS_UPDATER_PUBKEY` 時於設定頁提供一鍵簽章安裝，未簽章時無縫降級至 GitHub Releases 檢查，且 `SettingsPage` 動態讀取 `package.json` 版本號）；升級 `.github/workflows/ci.yml` 新增 `ubuntu-22.04`（`.AppImage` + `.deb`）三平台正式打包與條件式簽章 `latest.json` 產出。
- **安全審查與驗證**：執行 Diff 安全審查並修補 `proofing.rs` 輸出路徑穿越／副檔名／`images` 子目錄符號連結檢核；`pnpm audit:dependencies` 0 漏洞、`pnpm test:contrast` 64/64、`pnpm build` 0 錯誤、Vitest `54/54`、Playwright E2E `56/56`、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 0 警告與 `cargo test` `66/66` 全數通過，正式升版發佈 **`v1.0.0`**。

### 任務 35　Phase 3A GPU 診斷、次世代格式／真 RAW 引擎與棚拍 Live Ingest（`v0.13.0`）

- **C1：WebGL2 GPU Loupe 即時診斷管線**：新增 `src/lib/gpuLoupe.ts` 與 `src/components/review/GpuLoupeCanvas.tsx`，以單一 WebGL2 Fragment Shader 直接上傳 `HTMLImageElement` 紋理（零 CPU `getImageData` 複製），即時合成線性空間暫時 `±2 EV` 曝光模擬、亮部保護暗部提亮（`+1`–`+3`）、`R / G / B / 灰階` 單通道檢視、溢位警示（`J`）與全解析度 3×3 Sobel 對焦峰值（`P`），不支援 WebGL2 時自動退回 2D Canvas Worker 與 CSS 退路；於 `LoupeView.tsx` 整合「曝光／通道檢視」收合卡片與預設開啟的「切圖時自動歸零」（嚴守非破壞，絕不寫入原檔或 XMP）。
- **C2：次世代格式（`.jxl`／`.avif`）與純 Rust `rawler` 真 RAW 引擎**：於 `paths.rs` 與 `thumbnails/mod.rs` 擴充 `.jxl` 與 `.avif`（AVIF 原圖透過 `image/avif` 直接串流至 WebView，macOS/Windows 縮圖走原生 ImageIO/WIC）；新增純 Rust `src-tauri/src/core/raw_engine.rs` 整合 `jxl-oxide = "0.12.6"`（純 Rust `moxcms`＋`rayon`，納入 `image_budget` 與解析度上限防 DoS）與 `rawler = "0.8.0"` 雙用途（1. Windows 無 Raw Image Extension／Linux 完整 RAW 顯影退路；2. `compute_raw_histogram` 指令按需讀取預解馬賽克感測器資料，扣除 `blacklevel`、正規化 `whitelevel` 計算真 RAW R/G/B 感測器直方圖與各通道溢位比例，含 64 筆記憶體 LRU 快取），並於 `LoupeHistogram.tsx` 新增 `預覽 JPG`／`真 RAW` 一鍵切換。
- **C3：多卡雙備份 Ingest 防護強化與棚拍 Live Ingest 即時追隨**：整合並強化 `src-tauri/src/core/ingest/` 與 `IngestDialog.tsx`（多卡唯讀、主／副雙目的地同步串流、BLAKE3 回讀校驗、多機時差校準、RAW+JPG 同號配對、雙卡槽去重、MHL／Markdown 報表；補強主／副目錄巢狀重疊防護、未模擬 IPC 陣列防禦與指令選單排序）；升級 `watcher.rs` 加入雙次大小＋檔案鎖寫入穩定性檢查（避免棚拍連線寫入大 RAW 時顯示半截破圖）；新增 `src/lib/liveIngest.ts` 與工具列／命令面板「棚拍即時追隨（Live Ingest）」開關，新照片寫入完成即無閃爍背景增量掃描、跳至最新畫面並同步第二螢幕，手動檢視舊照時自動暫停追隨並顯示「回到最新」按鈕。
- **安全 Diff 審查與驗證**：執行 `security-audit` Diff 審查並修補 3 項發現（`ingest/volumes.rs` Linux `eject_volume` 掛載路徑深度驗證、`ingest/engine.rs` Markdown 交接報告控制字元與表格跳脫、`raw_engine.rs` `rawler` 色矩陣長度守門防 release abort）；`pnpm audit:dependencies` 0 漏洞、`pnpm test:contrast` 64/64、`pnpm build` 0 錯誤、Vitest `53/53`、Playwright E2E `55/55`、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 0 警告與 `cargo test` `60/60` 全數通過。

### 任務 34　Phase 2 專業選片殺手功能組（`v0.12.0`）

- **B1：VIP 人物識別聚類與同臉並排**：新增獨立選配離線人物辨識模型包（`immich-app/buffalo_s` `w600k_mbf.onnx` ~13 MB，鎖定不可變 Commit SHA 與 BLAKE3 校驗）；於 `ai.rs` 保留 SCRFD-10G 完整 5 點關鍵點、新增 `core/faces.rs` 實作精準 2D Umeyama 相似變換 112×112 對齊（Standard 自動退回臉框裁切）、SQLite Schema v14（`person_clusters` + `face_embeddings` `f16` 向量）增量聚類、VIP 主角權重（背景路人閉眼／失焦不影響 VIP 評分、`E` 鍵優先跳 VIP、`AiBatchApplyDialog` 加權 VIP）；新增延遲載入 `PeopleDialog.tsx`（改名、設 VIP、合併與人物篩選）、`LoupeView` 人物名稱與 VIP 星標，以及 `CompareView`「同臉並排」自動臉部鎖定對比。
- **B2：純 Rust 相機 AF 對焦點疊層與深度 MakerNotes**：新增 `core/makernotes.rs` 零外部相依解析 Fujifilm、Sony、Canon、Nikon 主流機身 MakerNotes 與標準 EXIF `SubjectArea`，完整處理 EXIF Orientation `1`–`8` 座標旋轉校正並持久化於 Schema v14；單張檢視新增快捷鍵 `A`（整合於「輔助」選單與自訂快捷鍵）疊層繪製精準向量 AF 對焦框，側欄呈現對焦模式、快門數與軟片模擬。
- **B3：IPTC 關鍵字範本、Code Replacement 與離線自動標籤**：擴充 `decisions`（`keywords_json`、`iptc_json`）與 `export.rs` `quick-xml` 管線，安全合併寫入與匯入 `dc:subject`、`lr:hierarchicalSubject`、`dc:creator`、`dc:rights`、`photoshop:City`/`Country`（可選併入 B1 已命名人物名稱，完整保留 ACR／Lightroom 調色參數）；新增 `codeReplacement.ts`（`Object.create(null)` 防原型鏈污染，於單張備註／關鍵字與彈窗支援 `\代碼\` 即時展開）、`semantic.rs` `suggest_semantic_tags_for_photos` 零樣本離線自動標籤，以及延遲載入 `IptcDialog.tsx` 三頁籤編目介面。
- **B4：雙平台實體硬體控制器（Gamepad + 原生 MIDI）**：前端 `useHardwareController.ts` 以 Web Gamepad API 支援藍牙手把（8BitDo Micro／Joy-Con／Xbox／DualSense 預設、防連發與類比搖桿 1:1 平移）；後端新增 `core/midi.rs` 透過目標平台條件相依 `midir = "0.10"`（macOS CoreMIDI + Windows WinMM，Linux CI 零額外相依）推播節流 `cadris://midi-input` 事件，並於 `SettingsPage` 新增「硬體控制器」分區支援互動按鍵／旋鈕錄製。
- **安全審查與驗證**：執行 `security-audit` Diff 審查並修補 3 項防護（`parseCodeReplacementTable` `Object.create(null)` 防 CWE-1321、`faces.rs` 控制字元過濾與合併上限、`semantic.rs` 請求路徑上限），另修正 E2E 未模擬 IPC 回應之陣列型別防禦；主題對比 `64/64`、TypeScript 建置、Vitest `41/41`、Playwright E2E `53/53`、`pnpm audit` 0 漏洞、`cargo fmt`、`cargo clippy --all-targets -- -D warnings` 0 警告與 Rust `53/53`（含真實 `w600k_mbf.onnx` BLAKE3 與推論驗證）全數通過。

### 任務 33　全面校對並同步專案文件至 `v0.11.0` 與統一 CI 狀態

- 全面盤點並更新 `README.md`、`docs/architecture.md`、`docs/release-smoke-test.md`、`docs/performance-ui-review.md`、`docs/product.md` 與 `HANDOFF.md`。
- 修正殘留的過期描述：將 `docs/architecture.md` 中 `useSemanticSearch.ts`、`cadris://semantic-download-progress` 與 Rust 測試表由舊版 `CLIP`／`Schema v12` 更新為 `SigLIP 2`／`Schema v13`／`original-v3` JPEG 95＋ICC，並將 `cadris-photo://` 協定說明由舊版 `Access-Control-Allow-Origin: *` 同步為白名單 Tauri 來源＋`Vary: Origin`＋`X-Content-Type-Options: nosniff` 與 CSPRNG nonce，同時補齊符號連結與安全邊界說明。
- 補齊 `README.md` 視覺相似場景堆疊／找相似操作與快捷鍵（`Enter`/`Esc`）、`original-v3` 預覽快取說明與 `CADRIS_TEST_PRO_MODELS_DIR`／`CADRIS_TEST_SEMANTIC_MODELS_DIR` 實機測試環境變數；更新 `docs/release-smoke-test.md` 涵蓋 `v0.11.0`（`original-v3` JPEG 95＋ICC、背景自動分析開關、Magic Number、SigLIP 2 語意搜尋、視覺相似滑桿與找相似）實機驗收項目，並更新 `docs/performance-ui-review.md` 與 `docs/product.md` 摘要。

### 任務 32　整併 GitHub Actions 為單一統一管線（`ci.yml`）

- 將原先分開監聽 `push: branches: [master]` 與 `push: tags: ["v*.*.*"]` 的 `.github/workflows/quality.yml` 與 `.github/workflows/release.yml` 整併為單一 `.github/workflows/ci.yml`（`CI & Release`），消除推送新版本與標籤時一次觸發兩條 Actions、重複建置 Linux／macOS／Windows 的問題。
- 新增前置 `detect` 關卡：驗證 `package.json`、`src-tauri/tauri.conf.json` 與 `src-tauri/Cargo.toml` 版本號一致，並以 `git ls-remote --exit-code --tags origin "refs/tags/v<version>"` 即時判斷遠端是否已存在對應標籤；往後僅需升版並推送 `master`（不再需要另外 `git push` 標籤），即可於同一條管線自動完成品質驗證、雙平台打包、產生 `SHA256SUMS.txt` 並透過 `gh release create --target "$TARGET_SHA"` 建立標籤與公開 GitHub Release（亦保留 `workflow_dispatch` 手動 `force_release` / `draft` 選項）。
- 同步更新 `README.md`、`docs/architecture.md` 與 `HANDOFF.md`。

### 任務 31　AI 選片大腦與極速核心升級與安全強化（v0.11.0）

- **A1：Original（1:1）衍生快取去 PNG 化**：更新 `models.rs`、`thumbnails/{cache.rs, decode.rs, mod.rs}` 與 `commands/library.rs`，不透明 RAW / HEIC / TIFF 之 `Original` 衍生預覽改存高品質 JPEG（Quality 95＋完整保留 ICC，快取鍵升級 `original-v3`），僅來源具實質 Alpha 透明像素時存 PNG；macOS `ImageIO` 透過 `CGImageGetAlphaInfo` 分流、Windows WIC 對已知不透明相機格式略過 32bpp RGBA 轉換。
- **A2：SigLIP 2 多語語意引擎與 `f16` 向量快取**：以 `onnx-community/siglip2-base-patch16-224-ONNX`（Apache 2.0，鎖定不可變 SHA 與 BLAKE3 校驗）全面取代舊英文版 CLIP ViT-B/32，引入純 Rust `tokenizers 1.0` 與 `half 2.7`（移除硬編碼中英詞表）；SQLite 升級至 Schema v13 以精簡 `f16` BLOB（768 維 1,536 bytes）儲存向量，並於 `SemanticState` 建立圖庫級 Rust 記憶體向量快取與快取稀疏 k-NN 圖，支援 Rayon 平行檢索、以圖找相似（`find_similar_photos`）與毫秒級門檻分群（`cluster_visual_similarity`）。
- **A3：ONNX 動態批次推論與單次解碼合併管線**：`ai.rs` 支援美學模型（NIMA / CLIP-IQA+）動態 Batch 推論並保留單張退路；`assistance.rs` 與 `semantic.rs` 改為 Producer-Consumer 有界佇列批次管線，於兩組模型皆安裝時以單次 512px 解碼同步計算品質評分與 SigLIP 2 向量；設定頁新增預設關閉的「開啟圖庫時自動於背景執行 AI 分析與語意索引」開關。
- **A4：視覺相似場景堆疊、找相似與 Magic Number**：將 `collapseBurstItems` 抽象為 `collapsePhotoStacks` 與 `buildVisualGroupsFromClusters`（無向量時自動退回 pHash 並提示建立索引）；`LibraryToolbar` 提供「不折疊／時間連拍／視覺場景」切換與即時相似度滑桿（75%–95%）；命令面板與圖庫整合「找相似照片」篩選橫幅（`Esc` 返回）；`AiBatchApplyDialog` 新增「每組相似場景優先保留最佳 1 張」與「目標保留張數（Magic Number）」預覽套用（維持 RAW+JPEG 成對與單步復原）。
- **安全 Diff 審查與修補**：透過 `security-audit` diff-review 流程審查本次變更並修補 3 項發現：`load_semantic_embeddings` 加入 `MAX_VECTOR_INDEX_ENTRIES = 100_000` SQL 上限、`decode_embedding_blob` 拒絕 `NaN`/`Inf` 向量、`sparse_neighbors` 超大圖庫改採線性滑動視窗避免 $O(N^2)$ 卡死；`build_thumbnail_with_refresh` 與 `valid_thumbnail_cache` 新增 `ensure_safe_cache_directory` 阻擋 `.cadris/thumbnails` 符號連結逃逸；`Siglip2Tokenizer::encode` 限制查詢長度（512 字元）並對 `threshold`/`min_similarity` 補齊 `is_finite()` 檢查。

### 任務 30　專案資料夾架構整理

- 清理空目錄 `.codex/`、過期審查紀錄 `.impeccable/critique/`（3 份）與早期圖示草稿 `docs/assets/icon-concepts/`（26 個檔案）。
- 將根目錄 `PRODUCT.md` 歸位至 `docs/product.md`，集中專案產品與技術文件於 `docs/`。
- 建立 `src/components/dialogs/`，統一收攏原先散落於 `layout/` 與 `gallery/` 的 4 個延遲載入彈窗元件與其測試（`CommandPalette`、`AnalyticsReportDialog`、`CopyPicksDialog`、`AiBatchApplyDialog`），並同步更新所有匯入路徑、`README.md` 與 `docs/architecture.md`。

### 任務 29　全介面視覺精修與安全審計修補（v0.10.0）

- **全介面視覺精修**：修復彈窗開啟時提示氣泡遮擋底部按鈕的問題；導入 `--surface-elevated` 消除命令面板與彈窗文字穿透；補齊審片統計關閉按鈕與彈窗內開關樣式；收斂午夜藍預設光暈為中性冷藍、統一底片帶「保留」綠色徽章與底部縮放玻璃膠囊；優化單張資訊欄去重與排版節奏、3 張並排比較滿高並列與 390px 行動版篩選列配置。
- **全程式安全審計與修補**：
  - Windows 移除 `cmd /C start` 與 `explorer /select,` 參數串接，改採原生 Win32 `ShellExecuteW` 與 `SHOpenFolderAndSelectItems`，根除檔名／URL 命令注入與逗號參數注入，並嚴格驗證外部編輯器路徑。
  - 收緊 `validate_release_url`（阻擋 `..` 路徑跳脫、查詢／片段與 shell 特殊字元）並限制更新檢查重導次數與回應大小上限（512 KB）。
  - 補齊語意模型載入前 BLAKE3 完整性驗證、下載串流位元組上限與 `create_new` 獨佔暫存檔建立，與 AI 模型安全防線對齊。
  - 修補 `sync_inplace_xmp_sidecars`、`copy_picks_impl`、`open_manifest`、`clear_thumbnail_cache` 與 `export_report_file` 的符號連結逃逸／任意檔案覆寫與無界讀寫風險，並補強 CSV 公式注入防禦（涵蓋前導空白與換行）與備註長度上限。
  - 自訂預覽協定 `cadris-photo://` 由萬用 `Access-Control-Allow-Origin: *` 收斂為僅回傳白名單 Tauri 來源並補上 `X-Content-Type-Options: nosniff` 與系統 CSPRNG 隨機 nonce。
- **發行流程**：更新 `.github/workflows/release.yml`，推送 `v*.*.*` 標籤後於品質與雙平台建置通過時直接公開發布 GitHub Release（不存為草稿），並升級版本至 `0.10.0`。

### 任務 28　導入 Concept 09.1 單色品牌標誌系統與更新全專案文檔

- 依《Cadris 09.1 單色品牌標誌排列與使用規範手冊（Monochrome V1.0）》重建純單線單色標誌：更新 `public/cadris-logo.svg`（深色介面純白反白獨立標誌）、新增 `public/favicon.svg`（光學加粗微圖示並透過 `prefers-color-scheme` 適應深淺色分頁，於 `index.html` 載入）與 `docs/assets/cadris-brand-banner.svg`（橫式標語組合，`0.35H` 間距與 `1x` 安全留白）。
- 依平台規範與光學線寬補償重製 `src-tauri/icons/` 全套桌面圖示：macOS 64–512 px 與 `icon.icns` 採純黑圓角＋純白觀景窗角標徽章；Windows 方磚與多解析度 `icon.ico`（16–256 px）採午夜深藍 `#0D1B2A` 底＋純白獨立 C 標誌；32 px 以下（`32x32.png`、`Square30x30Logo.png`、`icon.ico` 16–32 px 幀）移除外圍角標並適度加粗筆畫。
- 更新啟動空白頁（`EmptyLibraryState.tsx`）於未開啟圖庫時呈現純白反白單線標誌（零外框、零陰影），並同步補齊 `.github/workflows/quality.yml`（限 `master` 觸發與 `concurrency` 防排隊）紀錄。
- 全面同步更新 `README.md`、`PRODUCT.md`、`docs/architecture.md`、`docs/release-smoke-test.md`、`docs/performance-ui-review.md` 與 `docs/task-log.md`。

### 任務 27　精簡篩選介面與整合單張控制列（v0.9.0）

- 已審進度條移至頂端選單列，圖庫篩選與搜尋列預設收合於單一「篩選列」按鈕（含作用中條件數徽章），點擊才展開。
- 進階篩選簡化為錨定浮動彈窗，移除與「AI 工具」選單重複的按鈕並將「AI 最佳加入比較」併入選單，展開時不再擠壓圖庫高度。
- 移除單張檢視覆蓋於照片上的浮動控制列，將縮放與 1:1 控制整合至底部評等欄旁，並將溢位、峰值與底片帶收合進單一「輔助」彈出選單。

## 2026-12-15

### 任務 26　修正單張峰值、溢位與直方圖顯示（v0.8.2）

- 自訂預覽協定回應補上 `Access-Control-Allow-Origin: *`，預覽圖片預設以 `crossOrigin="anonymous"` 載入，解決桌面版跨來源畫布汙染導致峰值、溢位與直方圖無法讀取像素的問題。
- 修正影像診斷 Web Worker 發生錯誤時未退回主執行緒造成請求停滯，以及同節點重試圖片時未重算診斷的邊界問題。
- 補強 Rust 協定標頭斷言、Worker 降級單元測試與 Playwright 實繪像素回歸測試。

### 任務 25　macOS 單張檢視原始像素（v0.8.1）

- 單張檢視依 macOS 螢幕像素密度計算 1:1 尺寸，按實際顯示大小繪製照片與診斷圖層，避免放大縮小後的合成圖層。
- 按鈕、雙擊、空白鍵與人臉定位採用相同的比例。調整視窗大小或更換螢幕時重新量測。
- 新增 WebKit Retina 測試，以單像素條紋的實際截圖檢查清晰度。

### 任務 24　大型圖庫審片效能與 macOS 安裝檔驗證（v0.8.0）

- 重用圖庫索引、拍攝時間和檔名排序，讓旗標、星等、色標與復原共用更新流程。圖庫和統計報告共用 AI 結果。
- 減少掃描、切換圖庫與取消縮圖的重複工作。自動同步 XMP 時只查詢指定照片。
- macOS 未配置 Apple 憑證時產出臨時簽署測試包，驗證封裝後與掛載 DMG 後的 App 簽章。正式發行仍需 Developer ID 和 Apple 公證。

### 任務 23　工具列、設定導覽與純黑主題（v0.7.0）

- 依六個分類呈現指令，與命令面板共用操作和可用狀態。將雙螢幕與審片報告收進「檢視」和「交付」。
- 設定加入側欄、窄版區段選單和主題色票。補充說明與模型清單可從各區資訊按鈕查看，保留進度和錯誤提示。
- 新增純黑主題，延用使用者原本的主題偏好。加入選單鍵盤操作、焦點返回、主題保存與窄版排版回歸測試。

### 任務 22：卡片資訊、預覽復原與背景工作（v0.6.0）

- 卡片依寬度排列旗標、星等、色標、連拍和 AI 提示。配對顯示實際格式，小卡片以額外檔案數量精簡呈現。
- 預覽失敗顯示原因和單張重試。支援單張建立完整預覽，保留使用者的僅讀快取偏好。
- 掃描、縮圖、AI、語意索引與模型下載整合到標頭，可展開各項進度。
- 加入損毀快取重建、請求失敗、窄版佈局與多項工作並行的回歸測試。
- 修正 Release 草稿工作未簽出原始碼時找不到倉庫的問題，為 GitHub CLI 明確指定目前倉庫。

## 2026-12-14

### 任務 21：發佈版本 v0.5.0
- **狀態**：已完成
- **主要變更**：版本號 `0.4.0` → `0.5.0`（`package.json`、`tauri.conf.json`、`Cargo.toml`/`Cargo.lock`、設定頁預設顯示），涵蓋專業高階 Pro AI 模型包與預覽協定讀檔強化；推送 `v0.5.0` 標籤以觸發 Release 工作流程（草稿）。

### 任務 19：提供「專業高階 Pro」本機 AI 模型包（CLIP-IQA+ / SCRFD-10G / OCEC-L），可與標準輕量版自由切換
- **狀態**：已完成
- **主要變更**：
  - **雙等級模型架構**：[ai.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/ai.rs) 新增 `AiTier`（`standard` / `pro`），模型規格支援多檔（`.onnx` + 外部 `.onnx.data`）、釘選不可變 commit URL、精確位元組數與 BLAKE3 校驗，下載先寫 `.tmp` 並於全數驗證後才一併改名；Pro 模型存放於 `models/pro/`，標準版維持原路徑與簽章（`v1:`），Pro 簽章為 `v2:pro:…`，切換等級時 SQLite 快取自動增量重算。尚未下載 Pro 時會逐角色退回已安裝的標準模型。
  - **Pro 模型**：美學／畫質 `CLIP-IQA+`（153.2 MB，Apache-2.0）取代 NIMA；人臉 `InsightFace SCRFD-10G`（16.9 MB）取代 UltraFace 並輸出五點特徵；閉眼 `OCEC-L`（6.4 MB）取代 OCEC-M。
  - **眼部精準對焦**：以 SCRFD 左右眼座標裁切眼部（寬約 0.55 × 兩眼距離、每眼三個尺度取最大值，避免瞇眼誤判閉眼），並以雙眼局部拉普拉斯銳利度判定近眼；[assistance.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/assistance.rs) 將最清晰眼睛位置存入 `eyeX / eyeY`，單張檢視按 `E` 或點人臉縮圖會直接定位到該眼。
  - **介面**：「設定 → 本機 AI 模型與品質分析」新增標準／Pro 分段切換，各自顯示安裝狀態、大小、下載與刪除；等級偏好存於 `localStorage`，切換時自動重載對應快取。IPC 的 `tier` 參數皆為選填，舊呼叫相容。
- **驗證結果**：Pro 三模型於 macOS CoreML 實機載入並推論（CLIP-IQA+ 約 40–70 ms、SCRFD-10G 約 140–230 ms；清晰圖 0.354 > 模糊 0.239 > 雜訊 0.223；多人合照 6/6 人臉且眼點落於人臉框內；正面睜眼人像 `eye_open = 1.000`）；`cargo fmt --check`、`clippy -D warnings`、Rust 測試、主題對比、Vitest、`tsc`、`vite build` 與 Playwright E2E 全數通過。

### 任務 20：強化預覽協定讀檔，避免巨大檔案或記憶體配置失敗導致整個程式中止
- **狀態**：已完成
- **主要變更**：根據 `cadris-protocol` 執行緒 `abort()` 當機報告（舊版 12/9 建置），[protocol.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/protocol.rs) 改以 `try_reserve_exact` 讀檔並設 768 MB 上限，超過回傳 413 而非中止行程，並移除回應建立的 `expect`（release 為 `panic = "abort"`）。
- **驗證結果**：`cargo fmt`、`clippy -D warnings` 與協定測試通過。

---

## 2026-12-09

### 任務 18：將 GitHub Actions 全數升級至原生 Node.js 24 版本（消除 Node.js 20 棄用警告）
- **狀態**：已完成
- **主要變更**：
  - 於 [.github/workflows/quality.yml](file:///Users/xuan/Code/Cadris/.github/workflows/quality.yml) 與 [.github/workflows/release.yml](file:///Users/xuan/Code/Cadris/.github/workflows/release.yml) 將所有仍在 Node.js 20 runtime 的 Action 升級至最新原生 `node24` 主版本：`actions/checkout@v4` → `@v7`、`actions/setup-node@v4` → `@v7`、`pnpm/action-setup@v4` → `@v6`、`actions/upload-artifact@v4` → `@v7`、`actions/download-artifact@v4` → `@v8`。
- **驗證結果**：YAML 語法檢查通過並推送至 `origin/master`，確認所有 `uses:` 均無殘留 Node.js 20 Action。

### 任務 17：逐項完成進階跨平台與攝影師工作流升級（手動更新檢查、廣色域 ICC、審片統計報告、雙螢幕預覽與選配離線 CLIP 語意搜尋）
- **狀態**：已完成
- **主要變更**：
  - **確認 `windows-latest` CI（`7466bb8`）全綠**：確認 GitHub Actions `Quality` 全數 5 個 job 通過，其中 `Native build (windows-latest)` 順利編譯 `windows_wic` 並通過 `windows_wic_decodes_jpeg_png_and_exif_orientation`（Rust `36/36`）；另查核 `ort-sys 2.0.0-rc.15` `dist.tsv` 僅提供 Apple Silicon（`aarch64-apple-darwin`）預編譯包，無 Intel Mac 預編譯支援，且 `ort` 上游最新仍為 `2.0.0-rc.15`。
  - **手動版本更新檢查（零新相依、維持預設完全離線）**：新增 [updater.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/updater.rs) 與 `check_app_update` / `open_release_url` IPC；僅於使用者手動點擊「設定 → 版本與更新 → 檢查更新」時以既有 `ureq` + `NativeTls` 查詢 GitHub Releases 並比對 SemVer，並嚴格白名單驗證官方 URL。
  - **廣色域色彩管理（ICC Profile 端對端保留 + Schema v12）**：新增 [color.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/color.rs) 解析 ICC `desc`/`mluc`、JPEG APP2、PNG `iCCP` 與 EXIF ColorSpace，於掃描時寫入 SQLite Schema v12 `library_photos.color_space` 並在 [LoupeView.tsx](file:///Users/xuan/Code/Cadris/src/components/review/LoupeView.tsx) 顯示廣色域標籤；於 [decode.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/thumbnails/decode.rs) 完整保留 `decoder.icc_profile()` 並透過 `set_icc_profile` 嵌入輸出 JPEG／PNG 縮圖。
  - **審片統計與交片報告**：新增 [analytics.ts](file:///Users/xuan/Code/Cadris/src/lib/analytics.ts) 與延遲載入 [AnalyticsReportDialog.tsx](file:///Users/xuan/Code/Cadris/src/components/layout/AnalyticsReportDialog.tsx)，依機身、鏡頭、焦段、光圈、ISO、色彩空間、星等／色標、拍攝日期與 AI 品質分佈即時繪製圖表，支援切換「全圖庫／目前篩選」、一鍵複製 Markdown 及透過 `export_report_file` 匯出 `.md`/`.json`。
  - **雙螢幕審片模式**：新增 [secondary.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/secondary.rs)、[SecondaryLoupeApp.tsx](file:///Users/xuan/Code/Cadris/src/components/review/SecondaryLoupeApp.tsx) 與 `capabilities/default.json` 多視窗權限，支援從標頭或命令面板開啟獨立第二視窗（自動定位至副螢幕、主視窗關閉自動回收、即時同步照片／主題／旗標／色標／EXIF 與 1:1 細節切換）。
  - **離線語意搜尋（獨立選配 MIT 授權 CLIP ViT-B/32 INT8）**：新增 [semantic.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/semantic.rs) 與 [useSemanticSearch.ts](file:///Users/xuan/Code/Cadris/src/hooks/useSemanticSearch.ts)，釘選不可變 Hugging Face commit 與 3 檔完整 BLAKE3 校驗碼（~155 MB，完全獨立於核心 15.8 MB AI 套件），實作純 Rust OpenAI CLIP Byte-Level BPE 分詞器、中英文攝影詞彙擴充與 SQLite Schema v12 `ai_semantic_embeddings` 增量向量快取，並於工具列提供「語意」搜尋切換。
  - **雙平台 `Release` 工作流程乾跑驗證與簽署環境變數修補**：於 GitHub Actions 實際乾跑 [.github/workflows/release.yml](file:///Users/xuan/Code/Cadris/.github/workflows/release.yml) 成功產出 Windows `release-windows-x64`（`.msi` + NSIS `.exe`，30.7 MB），並即時捕獲 macOS 未設定 `APPLE_CERTIFICATE` 時空字串環境變數觸發 `security import` 失敗的問題；改為僅在 secret 非空時才匯出 `APPLE_*` / `TAURI_SIGNING_*` 環境變數並重跑驗證。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `42/42`（含 CoreML 3 模型 + 實機下載 CLIP ViT-B/32 INT8 雙語語意排序 + Display P3 ICC 端對端保留 + SemVer 測試）、主題對比 `56/56`、Vitest `27/27`、`tsc`、`vite build`、Playwright Chrome E2E（`CI=1 --workers=2`）`37/37` 與 GitHub Actions `Quality`（5/5 jobs）全數通過。

### 任務 16：實作 Windows 原生 WIC 解碼、雙平台 GitHub Release 發行管線、`ort 2.0` GA 查核與 macOS 最新封裝重建
- **狀態**：已完成
- **主要變更**：
  - **Milestone 4.1 — Windows 原生影像解碼（WIC）**：於 [src-tauri/Cargo.toml](file:///Users/xuan/Code/Cadris/src-tauri/Cargo.toml) `[target.'cfg(target_os = "windows")'.dependencies]` 複用既有 `windows = "0.61"`（僅啟用 `Win32_Foundation`、`Win32_Graphics_Imaging`、`Win32_System_Com`、`Win32_System_Com_StructuredStorage`、`Win32_System_Variant`，無新增鎖定 crate）；於 [src-tauri/src/core/thumbnails/decode.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/thumbnails/decode.rs) 新增 `#[cfg(target_os = "windows")] mod windows_wic`，以 `thread_local!` RAII `ComGuard` 管理 `CoInitializeEx(COINIT_MULTITHREADED)`（相容既有 STA `RPC_E_CHANGED_MODE`）、透過 `IWICImagingFactory` 解碼 HEIC／HEIF／RAW、透過 `IWICMetadataQueryReader` 讀取統一 `System.Photo.Orientation`（含 HEIF `irot` 與 EXIF 274）、串接 `IWICBitmapScaler`（`Fant`／`HighQualityCubic`）與 `IWICFormatConverter`（`24bppRGB`／`32bppRGBA`）並接入 `create_platform_thumbnail`；於 [src-tauri/src/tests.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/tests.rs) 新增 `#[cfg(target_os = "windows")] windows_wic_decodes_jpeg_png_and_exif_orientation` 驗證 PNG Grid 縮放、RGBA Original、EXIF Orientation=6 旋轉與損毀檔案退路。
  - **Milestone 4.2 — `ort 2.0` 正式版狀態查核**：確認 crates.io 上游最新版本仍為 `2.0.0-rc.15`（本專案已釘選最新 RC），尚無 `2.0.0` GA 釋出，待上游發布正式版後再行遷移。
  - **Milestone 4.3 — 雙平台自動化發行管線**：新增 [.github/workflows/release.yml](file:///Users/xuan/Code/Cadris/.github/workflows/release.yml)，於推送 `v*.*.*` 標籤（或手動觸發）時先驗證標籤與 `package.json`／`tauri.conf.json`／`Cargo.toml` 版本一致並執行全套品質與安全審計關卡，再於 `macos-latest`（`aarch64-apple-darwin` 產出 `.dmg` + `.app.tar.gz`，支援選配 Apple 簽署與公證 secrets）與 `windows-latest`（`x86_64-pc-windows-msvc` 產出 `.msi` + NSIS `.exe`）建置安裝包，彙整產出 `SHA256SUMS.txt` 並建立草稿 GitHub Release。
  - **文件同步與非破壞原則確認**：同步更新 [README.md](file:///Users/xuan/Code/Cadris/README.md)、[docs/architecture.md](file:///Users/xuan/Code/Cadris/docs/architecture.md) 與版本藍圖，並明載 Windows 不使用 `IPropertyStore` 直接改寫照片原檔位元組，改以標準 `.xmp` Sidecar 維持非破壞式互通。
  - **重建最新 macOS 發行產物**：重新建置納入全部安全相依升級與最新修正之 `Cadris.app`（28 MB）與 `Cadris_0.4.0_aarch64.dmg`（12 MB）。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `38/38`（含 CoreML 3 模型端對端推論）、主題對比 `56/56`、Vitest `26/26`、`tsc`、`vite build`、Playwright Chrome E2E（`CI=1 --workers=2`）`34/34`（13.2s）、`.github/workflows/release.yml` YAML 語法檢查與 macOS LTO 正式建置全數通過（Windows WIC 編譯與單元測試將於推送後由 `windows-latest` CI 自動驗證）。

### 任務 15：修復第二輪 GitHub Actions 問題（RustSec 漏洞與相依升級、Windows 檔案鎖與 CI E2E SwiftShader 競態）
- **狀態**：已完成
- **主要變更**：
  - **修補全數 8 項 RustSec 漏洞、4 項 yanked 與 2 項 unsound 相依**：於 `src-tauri/Cargo.toml` 與 `Cargo.lock` 升級 `rusqlite 0.41.1`（`libsqlite3-sys 0.39.1` 修補 CVE-2026-119375）、`quick-xml 0.42.0`（修補 RUSTSEC-2026-0194/0195 並將 `export.rs` 升級至原生 UTF-8 `&str` 與 `Event::GeneralRef` / `normalized_value` API）、`cookie 0.18.3`、`serde_json 1.0.157`、`url 2.5.9`、`tokio 1.54.1`、`rustix 1.1.6`、`serde 1.0.230`、`pin-project-lite 0.2.19`；於 `.github/workflows/quality.yml` 改用 `taiki-e/install-action@cargo-audit` 搭配 `cargo audit --file src-tauri/Cargo.lock --deny yanked`，避開 `rustsec/audit-check@v2` 在 PR / 唯讀權限下的 `checks: write` 權限失敗並將審計時間從 2.5 分鐘縮短至數秒。
  - **修正 Windows `cargo test` 檔案佔用失敗（`Os { code: 32 }`）**：於 `src-tauri/src/core/thumbnails/mod.rs` 將背景修剪改為第 64 張觸發（`(seq + 1).is_multiple_of(64)`，避免第 1 張縮圖即啟動背景執行緒與測試刪除目錄競爭）；於 `src-tauri/src/tests.rs` 補齊 4 處 SQLite 測試在 `remove_dir_all` 前的 `drop(db)` 釋放檔案鎖。
  - **修正 Ubuntu CI Playwright E2E 4 項失敗**：於 `e2e/cadris.spec.ts` 修正非 macOS 文案正則空白（`/(Finder 標籤|系統標籤)會自動重試同步/`）；於 `playwright.config.ts` 在 CI 無 GPU 環境停用軟體 WebGL（`--disable-webgl --disable-webgl2`）消除 SwiftShader CPU 滿載導致的 4.8 分鐘逾時與 toast 提前卸載；並將 `App.tsx` 一般通知提示停留時間由 `1500ms` 調整為 `3000ms` 提升可讀性。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `38/38`、主題對比 `56/56`、Vitest `26/26`、`tsc`、`vite build` 與模擬 CI 旗標的 Playwright E2E（`--workers=2`）`34/34` 全數通過。

### 任務 14：修正 GitHub Actions 全數 CI 失敗（Linux/Windows Clippy、RustSec Audit、跨平台 E2E）
- **狀態**：已完成
- **主要變更**：
  - **修正 Linux／Windows `cargo clippy -D warnings` 失敗**：將 [src-tauri/src/core/sync.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/core/sync.rs) 的測試輔助 `sync_native_decision` 收斂為 `#[cfg(all(test, target_os = "macos"))]`，並將 [src-tauri/src/tests.rs](file:///Users/xuan/Code/Cadris/src-tauri/src/tests.rs) 內 `use crate::core::sync::read_native_finder_tags` 移入 `#[cfg(target_os = "macos")]` 區塊，消除非 macOS 平台的 `dead_code` 與 `unused_imports` 錯誤。
  - **修正 `rustsec/audit-check@v2` 找不到 `Cargo.lock`**：將 [.github/workflows/quality.yml](file:///Users/xuan/Code/Cadris/.github/workflows/quality.yml) 中無效參數 `cargo-lock: src-tauri/Cargo.lock` 改為官方支援的 `working-directory: src-tauri`。
  - **修正 Ubuntu CI Playwright E2E 兩項失敗**：於 [e2e/cadris.spec.ts](file:///Users/xuan/Code/Cadris/e2e/cadris.spec.ts) 將第 1 項測試的斷言放寬支援跨平台文案（`/(Finder|系統) 標籤會自動重試同步/`，解決 Linux 下 `isMacPlatform()` 回傳 `false`）；將第 2 項預覽載入態測試由容易受 CI 負載競態影響的固定 `350ms` 改為確定性 `releaseOriginalPreview()` 閘門。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `38/38` 與 Playwright Chrome E2E（`--workers=2`）`34/34` 全數通過。

### 任務 13：全面同步專案文件（`README.md`、`docs/architecture.md`、`docs/release-smoke-test.md`）並推送
- **狀態**：已完成
- **主要變更**：
  - 更新 [README.md](file:///Users/xuan/Code/Cadris/README.md)：同步 `v0.4.0` 與 Schema v11 實況（macOS 原生 `ImageIO` FFI 與純 Rust CR3/RAF/TIFF 內嵌預覽、完整快捷鍵表含 `6`–`9`/`F`/`J`/`P`/`E`/`⌘K`/`⌘R`/`⌘E`/`⌘A`/`Enter`、AI 分析 SQLite 快取、Finder 旗標與色標合併非同步同步、Copy Picks / `quick-xml` 原地 XMP 合併 / 外部決定匯入、最新前後端專案結構與更新後的已知限制）。
  - 更新 [docs/architecture.md](file:///Users/xuan/Code/Cadris/docs/architecture.md)：補齊 `copy_picks.rs`、`cadris://copy-picks-progress` 事件與最新前後端／Rust 測試覆蓋範圍。
  - 更新 [docs/release-smoke-test.md](file:///Users/xuan/Code/Cadris/docs/release-smoke-test.md)：補齊 `v0.4.0` 離線 AI 模型下載與 SQLite 快取還原、單張診斷（`J`/`P`/`E`/`F`）、Copy Picks、原地 XMP 合併與外部編輯器實機驗收項目。
- **驗證結果**：所有變更僅為 Markdown 文件，已檢視連結與表格格式並推送至 `origin/master`。

### 任務 12：完成 4 大方向系統性效能、架構與標準化優化（Schema v11 + ImageIO + Web Worker + Code Splitting + `quick-xml`）與 `v1.0.0` 規劃更新
- **狀態**：已完成
- **主要變更**：
  - **1. AI 分析結果 SQLite 持久化與增量重算（Schema v11）**：於 `.cadris/manifest.sqlite` 新增 `ai_assistance_cache` 表（以 `relative_path`、`size`、`modified_at`、`engine`、`model_signature` 驗證有效性）與 `cached_assistance` IPC；重開圖庫秒級還原既有 AI 分數與人臉座標，重跑 AI 分析僅重算新增、修改或模型版本升級的照片。
  - **2. 前後端效能與流暢度升級**：
    - **色彩標籤非同步同步佇列**：Schema v11 為 `native_sync_queue` 新增 `color_label` 欄位，重構 `core/sync.rs` 統一透過 `sync_native_metadata` 單次 `xattr` 讀寫同時同步旗標與色彩標籤，並以 `flush_and_spawn_native_sync` 非同步批次處理，消除大量色標同步卡頓。
    - **macOS 原生 `ImageIO` FFI 縮圖解碼**：於 `src-tauri/src/core/thumbnails/decode.rs` 新增 RAII 安全封裝之 `CoreFoundation` / `ImageIO` / `CoreGraphics` FFI，直接於行程內硬體加速解碼 HEIC／RAW 與生成縮圖並自動套用 EXIF 旋轉，免除每張啟動 `/usr/bin/sips` 行程開銷（保留 `sips` 作為退路）。
    - **ONNX OCEC 雙眼批次推論**：於 `core/ai.rs` 自動偵測動態 batch 維度，當左右眼裁切皆存在且模型支援時以 `[2, 3, H, W]` 單次前向推論完成（不支援時自動降級單張推論）。
    - **單張診斷移出主執行緒（Web Worker + 共用降採樣緩衝）**：新增 `src/workers/diagnostics.worker.ts` 與 `src/lib/diagnosticsRunner.ts`，`LoupeView.tsx` 對每張已載入照片只擷取並快取一份降採樣像素，透過 Transferable 送入背景 Worker 計算 RGB 直方圖、過曝／死黑溢位與 Sobel 對焦峰值，並直接傳給 `LoupeHistogram.tsx` 繪製。
  - **3. 架構模組化拆分與 Code Splitting**：
    - `src-tauri/src/core/thumbnails.rs`（1,270 行）拆為 `thumbnails/{mod.rs, raw_preview.rs, cache.rs, decode.rs}`。
    - `src/App.tsx`（2,327 行 → 1,748 行）抽出 `useReviewActions.ts`、`useDeliveryTools.ts`、`useCommandPaletteItems.ts` 三個領域 hook，並將 `SettingsPage`、`CommandPalette`、`AiBatchApplyDialog`、`CopyPicksDialog` 改為 `React.lazy` + `<Suspense>` 獨立 chunk 延遲載入。
  - **4. 標準 XML 解析器重寫 XMP 讀寫**：引入 `quick-xml 0.37` 重寫 `core/export.rs` 的 `merge_xmp_content` 與 `parse_xmp_metadata`，完整支援單引號屬性、子元素形式（`<xmp:Rating>4</xmp:Rating>`）與多 `<rdf:Description>` 區塊，同時無損保留 Adobe Camera Raw / Lightroom / IPTC 標籤並清除衝突殘留節點。
  - **5. 持續規劃 `v1.0.0`（Milestone 4）**：於路線圖補齊 Windows 原生 WIC 解碼架構設計、`ort 2.0` 正式版升級檢核清單與雙平台 GitHub Release 簽署發行管線規劃，並同步更新 `docs/architecture.md`。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `38/38`（含 SQLite AI 快取重用／失效、`quick-xml` 多區塊 XMP、色標佇列合併同步、macOS `ImageIO` 原生解碼與 CoreML 3 模型實機推論）、主題對比 `56/56`、Vitest `26/26`、`tsc`、`vite build`（成功輸出 4 個 lazy chunk 與獨立 `diagnostics.worker` chunk）、`impeccable detect`（0 缺陷）、Playwright Chrome E2E `34/34` 全數通過。

### 任務 11：修正單張檢視整張縮放與離線 AI 模型下載問題
- **狀態**：已完成
- **主要變更**：
  - **修正單張檢視無法縮放成整張**：於 `src/styles/App.css` 為 `.loupe` 明確補齊 `grid-template-rows: minmax(0, 1fr); overflow: hidden;`，並將 `.stage img.loupe-image` 與 `.compare-stage img` 改為絕對定位等比自適應（`position: absolute; inset: 0; margin: auto; max-width: 100%; max-height: 100%; width: auto; height: auto;`），徹底解決 macOS WebKit 高解析度照片撐開網格軌道導致畫面遭裁切的問題；於 `LoupeView.tsx` 補上縮放狀態時隨時顯示「適合」一鍵切回整張、雙擊切換「適合／1:1」，並修正編輯備註時誤重設圖片狀態的副作用。
  - **修正離線 AI 模型下載失敗**：於 `src-tauri/src/core/ai.rs` 新增 `build_download_agent()` 明確為 `ureq 3.6` 指定 `TlsProvider::NativeTls` 與 `RootCerts::PlatformVerifier`（修正停用 default features 後未自動啟用 NativeTLS 導致所有 HTTPS 下載失敗之缺陷），加入 `User-Agent` 與 `max_redirects(10)`；於 `useAiAssistance.ts` 與 `SettingsPage.tsx` 補齊立即下載中按鈕鎖定與可見錯誤提示（`role="alert"`）。
  - **重新封裝 macOS `v0.4.0`**：重建 `Cadris.app` 與 `Cadris_0.4.0_aarch64.dmg`。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `34/34`（含 `CADRIS_TEST_LIVE_DOWNLOAD=1` 實測 `ureq` + `NativeTls` 完整下載並通過 BLAKE3 校驗）、主題對比 `56/56`、Vitest `26/26`、`tsc`、`vite build`、Playwright Chrome E2E `34/34` 與 macOS 重新建置全數通過。

### 任務 10：Milestone 3 與 `v0.4.0` 正式版收斂、全套驗證與 macOS 封裝
- **狀態**：已完成
- **主要變更**：
  - **安全複製精選檔（`CopyPicksDialog` + `copy_picks.rs`）**：非破壞複製保留／3 星以上／目前篩選結果至目的地，支援 RAW+JPEG 成對、僅 RAW 或僅已算圖格式與子目錄保留；目標已有相同檔案（size + mtime）安全略過，不同檔自動加 `_2`/`_3` 尾碼避免覆蓋，拒絕複製至來源圖庫之內。
  - **原地標準 XMP Sidecar 安全合併**：`export.rs` 實作 `merge_xmp_content` 與 `sync_inplace_xmp_sidecars`，原子寫入同目錄 `.xmp` 更新 `xmp:Rating`、`xmp:Label` 與 `dc:description`，完整保留既有 Adobe Camera Raw / Lightroom / Capture One 調色參數與關鍵字；設定頁預設提供一鍵手動寫入並附選配「每次決定自動同步」（預設關閉）。
  - **色彩標籤（`6`–`9`）與單張備註**：SQLite Schema 升級至 v10（`decisions.color_label`、`decisions.note`），提供紅／黃／藍／紫四色標籤（全採主題語意 token、不使用綠色）、`⌘Z` 復原、macOS 多色 Finder 標籤同步、進階篩選與單張側邊欄自動去抖備註。
  - **外部決定匯入 ＋ Finder／外部編輯器整合 ＋ 純 Rust Canon CR3 內嵌預覽**：支援從同目錄 `.xmp`、macOS Finder 標籤或 JSON 安全匯入（預設僅補齊未審）；新增 `⌘R`（檔案總管顯示）與 `⌘E`（以系統預設或自訂外部修圖軟體開啟）；於 `thumbnails.rs` 實作純 Rust ISOBMFF 解析器擷取 Canon `.CR3` `PRVW`／JPEG 軌道內嵌預覽。
  - **版本升級與封裝**：將 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json` 統一升版至 `0.4.0`，同步更新 `README.md` 與 `docs/architecture.md`，清理舊版 `0.3.5` 封裝並建置全新 macOS `Cadris.app` 與 `Cadris_0.4.0_aarch64.dmg`。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `33/33`（含 Copy Picks、XMP 合併回讀、Schema v10、Canon CR3 預覽與 CoreML 3 模型實機推論）、主題對比 56 組、Vitest `26/26`、`tsc`、`vite build`、`impeccable detect`（0 缺陷）、Playwright Chrome E2E `33/33` 與 macOS `v0.4.0` 正式建置全數通過。

### 任務 9：Milestone 2（`v0.4.0-M2` — 專業攝影診斷與 AI 人像進階選片）
- **狀態**：已完成
- **主要變更**：
  - **即時 RGB／亮度直方圖 ＋ 曝光溢位（`J`）＋ 對焦峰值（`P`）**：新增 `src/lib/imageDiagnostics.ts` 與 `LoupeHistogram.tsx`；在 `LoupeView` 側邊欄繪製即時 RGB + Luma 直方圖與暗部／亮部溢位比例，並於主舞台疊加同步變換的過曝／死黑警示與非綠色高對比對焦峰值（支援 `J` / `P` 可自訂快捷鍵）。
  - **人臉 1:1 自動巡檢（`E` 鍵）＋ 側邊欄人臉放大條**：於 `AssistanceResult` 新增 `FaceFocusMetric[]` 回傳各張人臉正規化座標、個別銳利度與閉眼判定；`useViewportPanZoom` 新增 `focusLoupePoint` 精準 1:1 聚焦人臉，`LoupeView` 側邊欄呈現免重解碼的人臉局部裁切預覽列。
  - **離線閉眼偵測 ONNX 模型（OCEC-M）＋ AI 建議安全批次套用預覽**：於 `src-tauri/src/core/ai.rs` 釘選 `PINTO0309/OCEC` `ocec_m.onnx`（1.69 MB，含不可變 URL、位元組數與 BLAKE3 校驗）併入核心一鍵下載（合計 ~15.8 MB），於 `assistance.rs` 整合閉眼標記與選片扣分；新增 Liquid Glass 預覽彈窗 `AiBatchApplyDialog.tsx`（獨立勾選保留最佳／淘汰模糊閉眼、清晰度門檻、預設僅套用未審、單步 `⌘Z` 完整復原）並於 `AdvancedFilters` 補齊「疑似閉眼」篩選。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `29/29`（含 NIMA + UltraFace + OCEC-M CoreML 實機推論）、主題對比 56 組、Vitest `26/26`、`tsc`、`vite build`、`impeccable detect`（0 缺陷）、Playwright Chrome E2E `31/31` 全數通過。

### 任務 8：Milestone 1（`v0.4.0-M1` — 審片流暢度與操作手感大升級）
- **狀態**：已完成（所有驗證通過，待提交或續做 Milestone 2）
- **主要變更**：
  - **非阻塞續接審片橫幅＋最近圖庫＋拖放開啟**：SQLite manifest schema 升級至第 9 版（`review_sessions.active_filter`）；開啟曾審過的資料夾一律從第 1 張啟動並顯示非阻塞 `ResumeSessionBanner` 詢問是否跳回上次位置與篩選；新增 `recentLibraries`（`localStorage` 最多 10 筆）於 `EmptyLibraryState`（有紀錄時才顯示）與命令面板；新增 `resolve_library_folder` IPC 與 Tauri `onDragDropEvent` 支援拖放資料夾或單張照片直開所屬圖庫。
  - **單張底部底片帶（`LoupeFilmstrip` + `F` 快捷鍵）**：桌面端（`> 760px`）預設展開（76px 高、窗口化 ±24 縮圖、顯示保留／淘汰／星等／AI 最佳標記），手機端（`<= 760px`）預設收合，支援 `F` 鍵與 `.loupe-controls`「底片帶」按鈕切換，並加入可自訂快捷鍵 `toggle-filmstrip`。
  - **連拍自動堆疊摺疊＋並排比較「保留此張」一鍵勝出**：`LibraryToolbar` 新增「連拍堆疊」切換，`collapseBurstItems` 依「手動最佳 > AI 最佳 > 最高分 > 首張」挑選封面，摺疊狀態下按 `Z/X/U/0–5` 僅套用於封面（或封面 RAW+JPEG 配對），點擊 `連拍 ×N` 或按 `Enter` 原地展開；`CompareView` 新增「保留此張」，單次寫入勝出保留與其餘淘汰並推入單筆可復原歷史（一次 `⌘Z`/`Ctrl+Z` 全部還原）。
  - **液態玻璃命令面板（`CommandPalette` + `⌘K`/`Ctrl+K`）**：全域 `⌘K`/`Ctrl+K` 與標頭「指令」膠囊開啟，提供操作、篩選、智慧集合、7 套主題與最近圖庫的即時搜尋與完整鍵盤導覽。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `29/29`、主題對比 56 組、Vitest `21/21`（含 `collapseBurstItems` 與 `CommandPalette` 測試）、`tsc`、`vite build`、`impeccable detect`（0 缺陷）、Playwright Chrome E2E `29/29`（含 4 項 M1 新增 E2E 測試）全數通過。

### 任務 7：Release 0（`v0.3.5` 基線收斂、推送與 macOS 重新封裝）
- **狀態**：已完成
- **主要變更**：
  - 將 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 與 `src-tauri/tauri.conf.json` 版本號統一升級至 `0.3.5`。
  - 整合 Liquid Glass 液態玻璃介面改造與 Phase 1–4 全專案修復提交並推送至 GitHub `origin/master`。
  - 清理舊版 `0.3.4` 封裝並建置全新 macOS `Cadris.app` 與 `Cadris_0.3.5_aarch64.dmg`。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `28/28`、主題對比 56 組、Vitest `17/17`、`tsc`、`vite build` 與 Playwright E2E `25/25` 全數通過。

### 任務 6：全專案深度稽核與 Phase 1–4 完整修復優化
- **狀態**：已完成（收斂至 `v0.3.5`）
- **主要變更**：
  - **Phase 1（P0 嚴重缺陷與安全修復）**：修正 `LoupeView` / `CompareView` 未縮放方向鍵被吞掉問題、方形格點虛擬化補齊 `GRID_GAP`（14px）、縮圖請求佇列加入 `cacheGeneration` 世代與身分防護、XMP 匯出路徑穿越防護、CSV 公式注入中和、ONNX 模型 URL 釘選不可變 commit SHA 與 BLAKE3 完整性校驗、`outputs.len()` 與 `NaN` 防護、二次掃描保留未解決改名衝突、Finder 同步佇列防隊頭阻塞、`watcher` canonical 路徑修正、自訂協定 404 改為 `Cache-Control: no-store` 與 16,384 token 上限。
  - **Phase 2（效能與資源優化）**：`LoupeView` 液態玻璃僅在平移／縮放互動期間啟用 `live` 並限定 `backdrop=".stage"`；`BottomDock` 容器補齊 `swell={false} pull={false}` 並關閉一般工具列全域 `cursorLight`；照片模式改用穩定 row `key` 與 ref 穩定 `selectPhoto`；將 `xattr`、匯出寫檔、快取掃描與快照寫檔移出 `DbState` 全域鎖；改用背景非同步快取修剪、TIFF 串流讀標頭擷取單一內嵌預覽、`thread_local!` 重用 `fir::Resizer` 與獨立 `AI_POOL`。
  - **Phase 3（格式相容與 AI 準確度）**：修正 RAW+JPEG 單組配對選取、日期區間支援 EXIF 與 ISO 格式、中文路徑 `optionId` 防碰撞、鍵盤設定頁隔離／`Esc` 返回／IME 保護／`Cmd/Ctrl+A`／`+` 放大；補上 Panasonic RW2 魔術字 `0x0055`、TIFF `SubIFDs` 型別 `13` 與大 IFD 偏移；UltraFace / NIMA 改用保持長寬比 letterbox 前處理、直幅 RAW EXIF 旋轉與標準 9×8 dHash；修正暫停工作階段排序與 `build.rs` 多路徑搜尋目錄。
  - **Phase 4（架構、無障礙、測試與 CI）**：抽出強型別 `src/lib/tauriApi.ts`、`src/hooks/useAiAssistance.ts` 與 `ErrorBoundary`；`index.html` 改為 `lang="zh-Hant"` 並補齊 `aria-activedescendant` 與動態快捷鍵提示；強化主題對比腳本（56 組對比 + `rgb`/`hsl`/`oklch` 偵測）與 `.github/workflows/quality.yml`（雙平台 `clippy`、`rust-cache`、`rustsec/audit-check`）。
- **驗證結果**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、Rust `28/28`（含 CoreML ONNX BLAKE3 實機驗證）、主題對比 56 組、Vitest `17/17`、`tsc`、`vite build`、`impeccable detect`（0 缺陷）、Playwright Chrome E2E `25/25` 全數通過。

---

## 2026-12-08

### 任務 5：編譯 macOS 正式版執行檔與安裝檔（v0.3.4）
- **狀態**：已完成
- **產物**：
  - `src-tauri/target/release/bundle/macos/Cadris.app`（28 MB）
  - `src-tauri/target/release/bundle/dmg/Cadris_0.3.4_aarch64.dmg`（12 MB）

### 任務 4：導入 Liquid Glass 液態玻璃介面（參考 `bilalgursen/liquid-glass`）
- **狀態**：已完成（收斂至 `v0.3.5`）
- **主要變更**：
  - 原樣導入零外部相依 WebGL2 液態玻璃引擎至 `src/components/liquid-glass/`（`engine.ts`、`dom-snapshot.ts`、`glass-layer.tsx`、`glass-lens.tsx`），並建立暗色光學預設 `src/lib/glassOptics.ts`。
  - 升級 `AppHeader`、`LibraryToolbar`（`<GlassLens>` 滑動折射透鏡）、`BottomDock`（浮動玻璃膠囊與星等選單）、`EmptyLibraryState`、`ScanProgressDialog`、`LoupeView`、`CompareView` 與 `.shortcut-toast`。
  - 新增真實 DOM `.ambient-backdrop` 供 WebGL2 折射，同步 `document.documentElement.dataset.theme` 支援 7 套主題自動重繪，更新 Tauri CSP `img-src`。
  - 完成桌面（`1440×900`）與手機（`390×844`）實機截圖目視檢查並修正星等換行、孤字與手機版工具列排版。
- **驗證結果**：7 套主題對比、Vitest、`tsc`、`vite build`、`impeccable detect` 與 Playwright E2E `25/25` 全數通過。

### 任務 3：整合本機離線 ONNX AI 審片引擎與首次開啟速度優化
- **狀態**：已完成並推送至 `origin/master`（Commit `108073d`）
- **主要變更**：
  - 加入首次開啟非阻塞掃描進度、背景縮圖預熱進度列（`ThumbnailWarmupBar`）與漸進式單張預覽。
  - 實作 Fujifilm `.RAF` 與 TIFF RAW 內嵌 JPEG 預覽擷取、前景優先預熱禮讓、in-flight 去重與鄰張預載加速。
  - 整合 `ort`（CoreML / DirectML / CPU）本機離線 AI 引擎，支援一鍵下載 NIMA 美學模型與 UltraFace 人像對焦模型，提供模糊偵測與非破壞式最佳照片推薦。

### 任務 2：清理舊編譯產物並建置 macOS v0.3.4 封裝
- **狀態**：已完成
- **主要變更**：清除舊目標檔並重新建置 `Cadris.app` 與 `Cadris_0.3.4_aarch64.dmg`。

### 任務 1：重整資料夾架構與更新專案文檔
- **狀態**：已完成並推送至 `origin/master`（Commit `37d76b4`）
- **主要變更**：
  - 將 `src/` 重構為 `styles/`、`types/`、`lib/`、`hooks/`、`components/{common,layout,gallery,review,settings}/`；`src-tauri/src/` 拆分為 `core/`、`commands/`、`models.rs`、`tests.rs`。
  - 整理圖示草稿至 `docs/assets/icon-concepts/`，移除未使用的行動端圖示目錄與空資料夾，並更新 `README.md`、`PRODUCT.md`、`docs/release-smoke-test.md` 與新增 `docs/architecture.md`。
