# Cadris 架構說明

本文件說明 Cadris 的目錄分層、前後端邊界、Tauri IPC 命令、影像預覽管線、本機資料庫模型與測試策略。

效能量測、閃退診斷與各畫面檢查結果見[選片效能與介面檢查](performance-ui-review.md)。

## 目錄分層

```text
Cadris/
├── src/                               # React 19 + TypeScript 前端
│   ├── main.tsx                       # React 掛載入口
│   ├── App.tsx                        # 應用程式主殼、圖庫狀態與工作流編排
│   ├── styles/
│   │   └── App.css                    # 介面版面與八套主題 CSS tokens
│   ├── types/
│   │   └── photo.ts                   # 領域模型、篩選與 IPC 型別定義
│   ├── lib/
│   │   ├── constants.ts               # 格點尺寸、副檔名、主題與預設快捷鍵
│   │   ├── format.ts                  # 檔案大小、星等、時間、排序與快捷鍵格式化
│   │   ├── format.test.ts             # 格式化與 CJK DOM ID 防碰撞測試
│   │   ├── glassOptics.ts             # WebGL2 液態玻璃暗色光學預設參數（折射／高光／色散）
│   │   ├── tauriApi.ts                # 強型別 Tauri IPC 命令封裝層
│   │   ├── preferences.ts             # localStorage 偏好讀寫與範圍驗證
│   │   ├── library.ts                 # RAW 配對、連拍與視覺相似場景堆疊（collapsePhotoStacks）、多選、快取鍵與格點導覽
│   │   ├── library.test.ts            # 圖庫規則 Node 單元測試
│   │   ├── thumbnailCache.ts          # 預覽來源 LRU 快取、世代防護與優先權排程佇列
│   │   ├── thumbnailCache.test.ts     # 排程佇列、世代競爭與併發上限測試
│   │   ├── loupe.ts                   # macOS Retina 1:1 像素密度量測與實繪尺寸定位
│   │   ├── previewFailure.ts          # 預覽失敗原因分類與使用者提示文案
│   │   ├── previewFailure.test.ts     # 預覽失敗分類單元測試
│   │   ├── radioKeys.ts               # 分段切換與選單方向鍵導覽輔助
│   │   ├── imageDiagnostics.ts        # RGB 直方圖、曝光溢位與 Sobel 對焦峰值純演算法
│   │   ├── imageDiagnostics.test.ts   # 影像診斷演算法單元測試
│   │   ├── diagnosticsRunner.ts       # Web Worker 非同步影像診斷排程器（自動降級主執行緒）
│   │   ├── analytics.ts               # 審片統計、器材／曝光／色域彙整與 Markdown 交片報告格式化
│   │   └── analytics.test.ts          # 審片統計與 Markdown 報表單元測試
│   ├── workers/
│   │   └── diagnostics.worker.ts      # 單張直方圖與疊層計算背景 Worker（Transferable）
│   ├── hooks/
│   │   ├── useAiAssistance.ts         # 離線 AI 模型狀態、快取還原、下載與分析進度管理
│   │   ├── useSemanticSearch.ts       # 選配離線 SigLIP 2 多語模型下載、f16 向量索引、語意搜尋、找相似與視覺場景分群管理
│   │   ├── usePeopleClustering.ts     # 選配離線 ArcFace 人物辨識模型、人物聚類、改名、合併與 VIP 主角狀態管理
│   │   ├── useHardwareController.ts   # Web Gamepad API 輪詢（防連發與搖桿 1:1 平移）與原生 MIDI 映射調度器
│   │   ├── useReviewActions.ts        # 旗標、星等、色彩標籤、備註、復原與批次套用邏輯
│   │   ├── useDeliveryTools.ts        # 複製精選、XMP 合併、匯入決定與外部編輯器整合
│   │   ├── useCommandPaletteItems.ts  # 分類選單和命令面板共用的指令、可用狀態與快捷鍵
│   │   ├── useDialogFocus.ts          # 彈窗初始焦點、Tab 循環、Esc 關閉與焦點復原
│   │   ├── usePreferences.ts          # 偏好設定狀態與持久化同步
│   │   ├── useViewportPanZoom.ts      # 單張／比較檢視縮放與平移控制
│   │   └── usePhotoKeyboard.ts        # 全域鍵盤操作與快捷鍵錄製
│   └── components/
│       ├── liquid-glass/              # WebGL2 液態玻璃引擎（源自 bilalgursen/liquid-glass：engine、dom-snapshot、GlassLayer、GlassLens）
│       ├── common/                    # 共用元件（CachedPhotoImage、ErrorBoundary、Icon）
│       ├── dialogs/                   # 延遲載入彈窗與對話框（CommandPalette、AnalyticsReportDialog、CopyPicksDialog、AiBatchApplyDialog、PeopleDialog、IptcDialog）
│       ├── layout/                    # 殼層版面元件（AppHeader、LibraryToolbar、BottomDock、EmptyLibraryState、BackgroundActivity、ReviewCompleteBanner、CommandMenus、ResumeSessionBanner）
│       ├── gallery/                   # 虛擬化圖庫與錨定浮動進階篩選（GalleryView、AdvancedFilters）
│       ├── ingest/                    # 獨立全頁記憶卡備份工作區（IngestWorkspace）
│       ├── review/                    # 無遮擋單張檢視、WebGL2 GPU 著色器診斷（GpuLoupeCanvas）、直方圖（含真 RAW 切換）、底片帶、比較與雙螢幕視窗（LoupeView、LoupeHistogram、LoupeFilmstrip、CompareView、SecondaryLoupeApp）
│       └── settings/                  # 設定頁面、分區導覽與說明框（SettingsPage、SettingsLayout、SettingsHelp）
├── src-tauri/                         # Rust + Tauri 2 桌面核心
│   ├── capabilities/default.json      # 主視窗權限設定
│   ├── icons/                         # macOS（觀景窗角標）／Windows（深色方形）Concept 09.1 單色桌面圖示（含 <=32px 光學加粗）
│   ├── tauri.conf.json                # 視窗、CSP 與打包設定
│   └── src/
│       ├── main.rs                    # 桌面執行檔入口
│       ├── lib.rs                     # Tauri Builder、協定註冊與命令總匯
│       ├── models.rs                  # 跨 IPC 序列化資料結構
│       ├── commands/                  # Tauri 命令層（依領域拆分）
│       │   ├── mod.rs                 # 命令匯出與背景阻塞執行輔助函式
│       │   ├── library.rs             # 掃描、搜尋、監看、預覽與技術提示命令
│       │   ├── decisions.rs           # 批次旗標／星等、歷程與連拍最佳照片命令
│       │   ├── sessions.rs            # 工作階段、決定快照與路徑遷移衝突命令
│       │   └── tools.rs               # 匯出、原生標籤同步與快取管理命令
│       ├── core/                      # 核心領域邏輯與系統整合
│       │   ├── mod.rs
│       │   ├── db.rs                  # SQLite manifest 開啟、遷移與全文索引
│       │   ├── paths.rs               # 路徑邊界檢查、副檔名過濾與安全枚舉
│       │   ├── scan.rs                # 並行掃描、EXIF 解析、BLAKE3 指紋與重命名遷移
│       │   ├── thumbnails/            # 模組化影像解碼與快取子系統
│       │   │   ├── mod.rs             # 執行緒池、in-flight 鎖、AVIF 原圖 MIME 與縮圖生成入口
│       │   │   ├── raw_preview.rs     # TIFF / RAF / Canon CR3 內嵌 JPEG 預覽擷取
│       │   │   ├── decode.rs          # Rust / jxl-oxide / rawler 解碼、macOS ImageIO FFI（含 sips 退路）與 Windows WIC COM 解碼
│       │   │   └── cache.rs           # BLAKE3 快取鍵、魔術位元組驗證與 LRU 修剪
│       │   ├── raw_engine.rs          # 純 Rust jxl-oxide 解碼、rawler 跨平台 RAW 顯影退路與按需真 RAW 感測器直方圖（含 LRU 快取）
│       │   ├── ingest/                # 多卡唯讀雙目的地備份、多機時差同步、RAW+JPG 同號配對、BLAKE3 回讀校驗與 MHL/Markdown 報告
│       │   ├── image_budget.rs        # 跨預覽、縮圖及 AI 工作池的影像記憶體排程
│       │   ├── protocol.rs            # 自訂 cadris-photo URI 協定、token 映射與 RFC 7233 HTTP 206 Range 分段串流（4 MiB 上限）
│       │   ├── geo.rs                 # EXIF GPS DMS 解析與內建 100% 離線全球城市反向地理編碼
│       │   ├── proofing.rs            # 離線浮水印客戶挑片包產生器（純 Rust 像素浮水印、Base64、單檔 HTML／目錄包與 JSON 回匯）
│       │   ├── review_delivery.rs     # 依現有索引與旗標同步已審照片
│       │   ├── explorer_links.rs      # Windows Shell Link 建立、驗證與清理
│       │   ├── sync.rs                # macOS Finder xattr 旗標／色標合併寫入與非同步重試佇列
│       │   ├── watcher.rs             # 外部資料夾變更監看、寫入穩定性檢查（防半截破圖）與棚拍 Live Ingest 事件派發
│       │   ├── ai.rs                  # ONNX Runtime（CoreML / DirectML / CPU）與離線模型管理（Standard / Pro 雙等級、Dynamic Batching 美學／閉眼批次推論、BLAKE3 校驗）
│       │   ├── assistance.rs          # Producer-Consumer 單次解碼合併管線（品質＋語意共用 512px 影像）、多尺度清晰度、人像對焦、SQLite 增量快取與最佳推薦
│       │   ├── color.rs               # 廣色域 ICC Profile 解析（desc / mluc）與 JPEG/PNG/EXIF 色彩空間偵測
│       │   ├── copy_picks.rs          # 非破壞精選照片複製、同檔略過與衝突自動改名
│       │   ├── export.rs              # CSV / JSON 與 quick-xml 標準 XMP Sidecar 讀寫合併（含關鍵字與 IPTC）
│       │   ├── faces.rs               # 選配離線 ArcFace MobileFaceNet（~13 MB）、5 點 Umeyama 對齊、f16 人臉聚類與 VIP 權重
│       │   ├── makernotes.rs          # 純 Rust 四大家（Sony/Canon/Nikon/Fujifilm）+ SubjectArea AF 對焦點與旋轉校正解析器
│       │   ├── midi.rs                # 跨平台原生 MIDI 輸入（macOS CoreMIDI / Windows WinMM via midir，Linux CI 零額外相依）
│       │   ├── secondary.rs           # 雙螢幕獨立審片預覽視窗管理與即時狀態同步
│       │   ├── semantic.rs            # 選配離線 SigLIP 2 Base INT8 ONNX（Apache 2.0）、tokenizers 1.0 多語分詞、SQLite f16 向量快取、Rayon 記憶體檢索／以圖找相似／快取稀疏鄰居視覺聚類
│       │   └── updater.rs             # 啟動及手動檢查 GitHub Releases 語意版本與安全開啟發行頁面
│       └── tests.rs                   # Rust 單元與整合測試
├── docs/
│   ├── product.md                     # 產品定位、工作流與互動原則
│   ├── architecture.md                # 本文件
│   ├── task-log.md                    # 專案任務完成紀錄
│   ├── release-smoke-test.md          # 發行前實機驗收清單
│   ├── performance-ui-review.md       # 選片效能與介面檢查紀錄
│   └── assets/
│       └── cadris-brand-banner.svg    # Concept 09.1 單色橫式標語橫幅（GitHub README）
├── e2e/cadris.spec.ts                 # Playwright 瀏覽器端對端流程測試（Chromium 與 WebKit Retina）
├── scripts/
│   ├── check-theme-contrast.mjs       # WCAG 對比度與 CSS token 檢查腳本
│   └── verify-macos-bundle.sh         # macOS App 封裝與掛載 DMG 簽章完整性驗證
└── public/
    ├── cadris-logo.svg                # Concept 09.1 純白反白介面標誌（標頭、空白啟動頁、雙螢幕待機）
    └── favicon.svg                    # Concept 09.1 光學加粗微圖示 Favicon（自動適應深淺色分頁）
```

## 前後端職責與資料流

Cadris 採「前端管理檢視與互動狀態、Rust 負責檔案系統與持久化真相來源」的分層：

- **前端（React / TypeScript）**
  - 管理篩選、排序、選取、比較清單、最多 50 步復原堆疊、單張縮放／平移與虛擬化捲動；重用圖庫索引與排序資訊，並由 `src/lib/loupe.ts` 依 macOS 螢幕像素密度計算單張 1:1 實繪尺寸與診斷疊層座標，在視窗縮放或更換螢幕時重新量測。
  - 透過 `src/lib/thumbnailCache.ts` 限制同時預覽請求上限（最多 6 個併發），依 `original > detail > grid` 優先排程，主視窗與副視窗共用排程。在單張檢視停留 350 ms 後，預先取得下一張的完整尺寸預覽來源。預載設為 0 或開啟設定時停止推測性預載，元件卸載時取消尚未啟動的佇列項目。
  - 僅將使用者介面偏好（主題、快捷鍵、格點大小／模式、預覽設定等）儲存在 `localStorage`；所有照片決定一律經由 Tauri 命令寫入圖庫資料庫。
- **後端（Rust / Tauri 2）**
  - 所有檔案 I/O、SQLite 讀寫、影像解碼與分析都透過 `commands::run_blocking` 移交至背景執行緒，避免阻塞 UI 執行緒。
  - 透過 `core::paths::library_photo_path` 嚴格驗證相對路徑，防止路徑穿越（`..`）與指向圖庫外部的符號連結。
  - 透過自訂非同步 URI 協定 `cadris-photo://`（Windows 為 `http://cadris-photo.localhost/`）串流本機影像，採用系統 CSPRNG 隨機 nonce、僅對白名單 Tauri 來源回傳 `Access-Control-Allow-Origin`（搭配 `Vary: Origin` 與 `X-Content-Type-Options: nosniff`），並配合前端 `CachedPhotoImage` 預設 `crossOrigin="anonymous"` 與 `diagnosticsRunner.ts`（Web Worker 失敗時自動降級主執行緒），確保單張直方圖、曝光溢位與對焦峰值於桌面 WebView 中可安全讀取畫布像素，且避免將大量二進位圖片轉成 Base64 `data:` URL。

## Tauri IPC 介面

### 命令清單

| 模組 | 命令 | 說明 |
|---|---|---|
| `commands::library` | `scan_library` | 遞迴掃描圖庫、重用未變更索引、遷移唯一重命名決定並回傳 `Photo[]` |
| `commands::library` | `resolve_library_folder` | 解析拖放進入視窗的資料夾或單張照片，回傳所屬圖庫根目錄 |
| `commands::library` | `search_library` | 使用 SQLite FTS 索引搜尋檔名、相機、鏡頭等中繼資料 |
| `commands::library` | `thumbnail_for` | 取得或生成 `grid` / `detail` / `original` 預覽並註冊 `cadris-photo` URL |
| `commands::library` | `watch_library` | 啟動目前圖庫資料夾的外部檔案變更監看 |
| `commands::library` | `analyze_assistance` | 以 Producer-Consumer 動態批次推論與單次解碼合併管線增量分析模糊、閉眼、美學並同步補齊 SigLIP 2 語意向量 |
| `commands::library` | `cached_assistance` | 重開圖庫時從 SQLite `ai_assistance_cache` 秒級還原相符版本的 AI 分析結果 |
| `commands::library` | `ai_model_status` | 查詢目前硬體加速器（CoreML / DirectML / CPU）與離線 ONNX 模型安裝狀態 |
| `commands::library` | `download_ai_models` | 下載並驗證離線 ONNX 模型至應用程式資料目錄（發送 `cadris://ai-download-progress`） |
| `commands::library` | `delete_ai_models` | 移除已下載的離線 ONNX 模型檔案以釋放空間 |
| `commands::library` | `semantic_model_status` | 查詢選配離線 SigLIP 2 語意模型安裝狀態與大小 |
| `commands::library` | `download_semantic_models` | 下載並驗證 SigLIP 2 Base INT8 多語模型並清理舊版 CLIP 檔案（發送 `cadris://semantic-download-progress`） |
| `commands::library` | `delete_semantic_models` | 移除已下載的離線語意模型檔案 |
| `commands::library` | `index_semantic_library` | 以 Producer-Consumer 動態批次（Batch 12）增量建立 768 維 `f16` 語意向量並快取至 SQLite（發送 `cadris://semantic-index-progress`） |
| `commands::library` | `semantic_search_library` | 以繁簡中文／日文／英文自然語言透過 Rayon 記憶體快取毫秒級檢索相符照片 |
| `commands::library` | `semantic_index_count` | 查詢目前已建立 SigLIP 2 語意索引的照片數量 |
| `commands::library` | `semantic_legacy_index_count` | 查詢圖庫中尚待升級的舊版 CLIP 索引筆數 |
| `commands::library` | `find_similar_photos` | 以指定照片的 SigLIP 2 向量於記憶體中執行 Rayon 平行餘弦檢索找出視覺相似照片 |
| `commands::library` | `cluster_visual_similarity` | 依相似度門檻（`0.70–0.99`）使用快取稀疏 k-NN 圖即時執行視覺場景連通分群 |
| `commands::library` | `suggest_semantic_tags` | 以 SigLIP 2 文字編碼器與記憶體向量快取為目標照片產出離線零樣本自動標籤建議 |
| `commands::library` | `face_id_model_status` / `download_face_id_model` / `delete_face_id_model` | 管理選配離線 ArcFace MobileFaceNet 人物辨識模型（BLAKE3 校驗） |
| `commands::library` | `cluster_library_people` / `list_library_people` / `update_person_cluster` / `merge_person_clusters` | 執行增量人物聚類、列表、改名、設 VIP 主角與合併重複人物群組 |
| `commands::decisions` | `save_keywords_batch` / `save_iptc_batch` | 批次更新關鍵字（附加／覆蓋／移除）與 IPTC 範本（可選合併已命名人物名稱） |
| `commands::tools` | `list_midi_ports` / `connect_midi_port` / `disconnect_midi_port` / `connected_midi_port` | 枚舉並連線原生 MIDI 控制器（macOS CoreMIDI / Windows WinMM） |
| `commands::decisions` | `save_decisions_batch` | 在單一交易中批次儲存旗標、寫入歷程並排入 Finder 標籤同步 |
| `commands::decisions` | `save_ratings_batch` | 在單一交易中批次儲存星等（0–5）與歷程 |
| `commands::decisions` | `save_color_labels_batch` | 批次儲存色彩標籤（紅／黃／藍／紫／清除）並同步至 macOS Finder 標籤 |
| `commands::decisions` | `save_photo_note` | 儲存單張備註至 SQLite（可同步至 XMP `dc:description`） |
| `commands::decisions` | `decision_history` | 查詢單張照片最近 30 筆決策歷程 |
| `commands::decisions` | `restore_history_entry` | 還原單筆決策歷程並同步更新歷程與標籤佇列 |
| `commands::decisions` | `burst_best_frames` | 讀取圖庫內已標記的連拍最佳照片 |
| `commands::decisions` | `save_burst_best_frame` | 儲存特定連拍組的最佳照片 |
| `commands::library` | `handoff_status` | 查詢本次開庫前狀態、交接紀錄、審片進度與跨機待辦，設定本次自動寫入意圖 |
| `commands::library` | `close_library` | 以 root 關閉圖庫，等待背景工作、寫回 WAL、停止監看並釋放寫入鎖 |
| `commands::sessions` | `resume_review_session` | 讀取最新審片工作階段 |
| `commands::sessions` | `update_review_session` | 儲存、暫停或繼續工作階段進度 |
| `commands::sessions` | `create_review_snapshot` | 將目前決定匯出至 `.cadris/snapshots/` 並寫入資料庫 |
| `commands::sessions` | `review_snapshots` | 列出最近 30 份決定快照 |
| `commands::sessions` | `merge_review_snapshot` | 安全合併快照，僅補回早於快照建立時間的決定 |
| `commands::sessions` | `decision_migration_conflicts` | 列出外部重命名導致的多候選路徑衝突 |
| `commands::sessions` | `resolve_decision_migration` | 依使用者選擇套用（`apply`）、保留（`keep`）或捨棄（`ignore`）舊決定 |
| `commands::tools` | `export_decisions` | 匯出全圖庫決定為 CSV、JSON 或 `Cadris XMP/` sidecar |
| `commands::tools` | `copy_picks_to_folder` | 非破壞複製精選檔至目的地（相同檔安全略過、不同檔自動加序號尾碼） |
| `commands::tools` | `sync_xmp_sidecars` | 原地安全合併寫入同目錄 `.xmp` Sidecar（保留既有 Lightroom／ACR 調色參數） |
| `commands::tools` | `client_comparison`、`adopt_replies` | 按挑片包比較，核對快照後採用或復原 |
| `commands::tools` | `delivery_history`、`delivery_progress`、`resume_delivery`、`pause_delivery`、`open_delivery_folder` | 讀取交付紀錄、重綁輸出位置、重試或重新輸出、暫停及開啟既有目錄 |
| `commands::tools` | `client_feedback` | 預覽、確認、讀取與撤銷最近一次客戶回覆匯入，依挑片包、照片識別及摘要比對 |
| `commands::decisions` | `save_review_batch` | 以單筆交易寫回比較、AI 套用、配對備註或混合復原 |
| `commands::tools` | `import_external_decisions` | 從同目錄 `.xmp`、macOS Finder 標籤或 JSON 安全匯入既有決定（預設僅補齊未審） |
| `commands::tools` | `reveal_in_file_manager` | 在 Finder／檔案總管顯示目前照片 |
| `commands::tools` | `open_in_external_editor` | 以系統預設或指定之外部修圖軟體開啟目前照片 |
| `commands::tools` | `preview_reviewed_items` | 唯讀核對目前裝置的捷徑或 Finder 標籤，產生確認時須重新驗證的差異摘要 |
| `commands::tools` | `sync_reviewed_items` | 核對保留與淘汰數量後，依平台建立捷徑或合併 Finder 標籤，回傳成功、移除、失敗數與前 100 筆問題 |
| `commands::tools` | `open_reviewed_folder` | 在 Windows 檔案總管開啟目前圖庫下的「Cadris 已審」 |
| `commands::tools` | `native_sync_status` | 查詢原生標籤同步可用性、待同步數與前 100 筆錯誤 |
| `commands::tools` | `retry_native_sync` | 重試目前待同步佇列 |
| `commands::tools` | `repair_native_sync` | 依資料庫現有決定重建同步佇列並重新寫入 Finder 標籤 |
| `commands::tools` | `cache_status` | 查詢衍生快取佔用空間、磁碟可用空間、上限與失敗紀錄 |
| `commands::tools` | `set_cache_limit` | 調整快取上限（256 MB–16 GB）並立即修剪超額檔案 |
| `commands::tools` | `clear_thumbnail_cache` | 清除記憶體預覽 token 與 `.cadris/thumbnails/` 衍生快取 |
| `commands::tools` | `export_report_file` | 將審片統計與交片報告匯出為 `.md` 或 `.json` 檔案 |
| `commands::tools` | `check_app_update` | 主視窗啟動或使用者手動檢查時查詢 GitHub Releases 並比對語意版本 |
| `commands::tools` | `open_release_url` | 驗證官方白名單後於系統瀏覽器開啟指定發行頁 |
| `commands::tools` | `open_secondary_display` | 開啟獨立雙螢幕預覽視窗並自動定位至副螢幕 |
| `commands::tools` | `close_secondary_display` | 關閉雙螢幕預覽視窗 |
| `commands::tools` | `sync_secondary_display` | 將目前照片、旗標、色標、主題與 1:1 狀態同步至副視窗 |
| `commands::tools` | `secondary_display_state` | 讀取副視窗目前保存的同步狀態 |
| `commands::tools` | `secondary_display_open` | 查詢雙螢幕預覽視窗是否開啟 |
| `commands::library` | `compute_raw_histogram` | 計算 RAW 感測器資料直方圖 |
| `commands::tools` | `export_proofing_pack` | 產生單檔或資料夾形式的離線客戶挑片包 |
| `commands::tools` | `install_app_update` | 透過已設定的簽署更新來源安裝更新 |
| `commands::ingest` | `list_ingest_directory_entries` | 只讀 rootPath 內 relativeDir 這一層，略過隱藏檔與連結，未建立的虛擬目錄回傳 exists=false |
| `commands::ingest` | `create_ingest_subfolder` | 在既有目的地建立單一子目錄，拒絕越界、連結、保留名及同名項目 |
| `commands::ingest` | `ingest_preview_url` | 只為已掃描或目前列出的圖片產生暫存 Grid 縮圖與唯讀 token，備份時暫停 |
| `commands::ingest` | `list_ingest_planned_files` | 依 planId、role 及 relativeDir 按需取得當層完整待寫清單，不受 300 筆預覽上限影響 |
| `commands::ingest` | `list_ingest_volumes` | 列出來源裝置與識別值 |
| `commands::ingest` | `scan_ingest_sources` | 掃描檔案並計算完整 BLAKE3 |
| `commands::ingest` | `preview_ingest_plan` | 依 scanId、偏移及目的地建立預覽與 planId |
| `commands::ingest` | `compare_clock_sync_shots` | 比較兩張參考照的拍攝時間 |
| `commands::ingest` | `start_ingest_job` | 以有效的 planId 啟動備份 |
| `commands::ingest` | `list_pending_ingests` | 讀取本機未結案批次摘要，損壞的批次顯示錯誤 |
| `commands::ingest` | `list_backup_history` | 列出本機已完成備份，與待恢復快照分離 |
| `commands::ingest` | `export_backup_checklist` | 匯出移除來源、絕對路徑和裝置身分的唯讀核對清單 |
| `commands::ingest` | `check_backup_copies` | 唯讀回讀核對、建立預覽，確認後重新核對並排他補缺 |
| `commands::ingest` | `preview_ingest_recovery` | 按 jobId 核對原裝置、來源、容量與主副碟內容，回傳各檔狀態和 token |
| `commands::ingest` | `resume_ingest_job` | 重建計畫並核對 jobId 與 token，僅補缺檔，強制回讀且停用自動退卡 |
| `commands::ingest` | `forget_pending_ingest` | 移除指定 jobId 在本機的快照與進度紀錄 |
| `commands::ingest` | `retry_failed_ingest` | 補傳未取消批次中失敗的目的地 |
| `commands::ingest` | `cancel_ingest_job` | 通知執行中的批次取消，已提交的檔案保留 |
| `commands::ingest` | `eject_ingest_volume` | 核對 jobId、sourceId、退卡資格與目前裝置後退出 |
| `commands::ingest` | `export_ingest_report` | 建立新 .mhl 或 .md 報表，拒絕覆寫 |

副螢幕透過獨立 capability 訂閱和解除事件，自訂命令只允許 `secondary_display_state` 與 `thumbnail_for`。主視窗負責對話框與更新。資料庫升級以交易更新結構與 user_version，較新版本的圖庫會被拒絕開啟。

### 雙欄備份範圍

雙欄共用 useIngest 的來源、日期與規劃狀態。目的地只讀取當前目錄，建立子資料夾前會核對最近瀏覽範圍與來源邊界。縮圖經過預覽授權檢查，最多保留 512 張 Grid 暫存影像，重新掃描時釋放。主副目的地各自依 plannedFolders 和當層明細與磁碟內容合併。

掃描回傳 files 與 availableDates。相同來源的配對共用代表照片的 capturedDisplay，優先使用拍攝時間，缺失時使用本機修改時間。介面與規劃器均以機身校正優先於來源卡校正，依校正後的日期套用 dateFilter（all 或 specificDate）。excludedKeys 使用來源 ID、雙冒號和相對路徑，排除任一檔即排除整組。缺省代表全部納入。規劃回傳 excludedDateCount、excludedManualCount、unselectedBySource 與依目的地區分的 plannedFolders。

前端按來源與配對 ID 保存手動排除，送出時依目前啟用的媒體展開成 excludedKeys。日期、命名及分類使用同一組代表時間。開始前，totalConsidered 必須等於使用者勾選檔數，主副目的地的空間需求分別以 spaces[].requiredBytes 顯示。

未選項包含媒體開關略過的檔案。部分卡不允許自動退卡或列入 safeToEjectSources。回讀驗證完整且無中斷、失敗與警告時，partialVerifiedSources 才提供該卡剩餘檔數。部分退卡需明確傳入 confirmPartial 並重新核對裝置。授予退卡資格與執行手動退卡時，系統會將支援的媒體相對路徑、大小及修改時間與原掃描清單比較。這項檢查補充傳輸時的完整雜湊與回讀校驗，不會再次逐位元組讀取整張卡。任何一張卡有排除項時，整批停用自動退卡。

備份、補傳、建立子資料夾與退卡共用互斥操作狀態。補傳後會用該批所有成功紀錄更新各目的地帳本。無法解析或版本過新的帳本保留原檔，禁止以空帳本取代。Markdown 報告記錄各卡未納入的檔數，與傳輸失敗筆數分開。

### 未完成批次與更新

主視窗啟動時讀取本機未完成批次數量，並在背景呼叫一次 `check_app_update`。僅有較新正式版才顯示提醒。掃描、儲存、備份或其他對話框結束後才顯示。安裝更新與執行備份共用互斥狀態，安裝須由使用者發起。

新批次在第一筆寫入前將版本化計畫同步至應用程式本機資料目錄的 `ingest-recovery`。每批 `.pending` 保存路徑、來源清單、選取、雜湊與目標規劃，`.progress` 記錄逐檔結果。這些檔案只供本機使用，含有使用者的路徑資訊。快照的 BLAKE3 用於偵測損壞。跨程序使用檔案鎖避免同時恢復、開始或刪除。恢復時重新驗證裝置、目錄、檔案和略過證據。預覽與確認都以實際磁碟內容為準。詳見[恢復規劃與驗收](ingest-recovery-plan.md)。

### 後端事件

- `cadris://ingest-progress` 提供每卡、每個目的地與整批的進度。最終命令回應提供 verifyMode、warnings、失敗項目和退卡清單。進度事件不授予退卡資格。

- `cadris://scan-progress`：掃描階段（含探索照片數、首次開啟標記 `isFirstOpen`）、已處理數與總數更新。
- `cadris://thumbnail-progress`：首次開啟或有未快取照片時，回報背景縮圖預熱的已完成張數、總數與完成狀態。
- `cadris://ai-download-progress`：下載離線 ONNX 模型時的即時位元組進度與完成狀態。
- `cadris://ai-analysis-progress`：執行 AI 品質分析時的逐張進度、使用引擎與完成狀態。
- `cadris://semantic-download-progress`：下載離線 SigLIP 2 多語語意模型時的即時位元組進度與完成狀態。
- `cadris://face-id-download-progress`：下載離線 ArcFace MobileFaceNet 人物辨識模型時的即時位元組進度與完成狀態。
- `cadris://midi-input`：由 Rust `midir` 監聽並節流推播之原生 MIDI 按鍵與相對旋鈕事件。
- `cadris://semantic-index-progress`：建立圖庫語意向量索引時的逐張進度與完成狀態。
- `cadris://copy-picks-progress`：複製精選照片至目的地時的逐檔進度與完成狀態。
- `cadris://secondary-sync`：同步主視窗選取照片、主題、旗標、色標與 1:1 狀態至副螢幕預覽視窗。
- `cadris://library-changed`：檔案系統監看器偵測到圖庫內照片新增、刪除、改名或寫入時發送，由使用者決定何時重掃。

[BackgroundActivity](../src/components/layout/BackgroundActivity.tsx) 將工作進度整合在標頭。圖庫工作依根目錄過濾，模型下載在切換圖庫時仍會顯示。展開明細後，每項工作有個別的進度與計數。

## 影像解碼與快取管線

- **單張重試**：`thumbnail_for` 接受選用的 `refresh`。前端保留共用請求的失敗原因，重試只移除該變體的 URL，對衍生圖沿用同一把路徑鎖，先寫暫存檔再替換。直接讀原圖的格式只重新取得 URL。重試後加上查詢參數避開 WebView 舊回應。僅讀快取時，使用者可明確要求為單一檔案建立預覽，不改全域偏好。

- **執行緒池隔離與前景優先**：掃描（`SCAN_POOL`，最多 8 執行緒）、前景縮圖（`THUMBNAIL_POOL`，最多 6 執行緒）、背景預熱（`WARMUP_POOL`，最多 2 執行緒）與協定回應（`PROTOCOL_POOL`，最多 4 執行緒）各自獨立；只要前景有可視縮圖或單張請求進行中，背景預熱會自動禮讓，並依圖庫順序預熱。
- **單一快取路徑去重**：同一個快取路徑同時被前景與背景請求時，透過 in-flight 鎖避免重複解碼同一張影像。
- **RAW 內嵌預覽加速與平台原生解碼**：Fujifilm `.RAF`、Canon `.CR3`（ISOBMFF `PRVW`／JPEG 軌道）與 TIFF 結構 RAW（`.DNG`、`.NEF`、`.ARW`、`.CR2`、`.ORF`、`.RW2`）在生成 `grid`／`detail` 縮圖時，會優先擷取檔案內嵌 JPEG 預覽並依模式選用 `Bilinear`／`CatmullRom`／`Lanczos3` 縮放，避免為小縮圖呼叫完整 RAW 解馬賽克。對於 HEIC／HEIF、RAW `original` 或純 Rust 無法直接解碼的格式，macOS 走行程內 `ImageIO` FFI（`/usr/bin/sips` 為退路），Windows 走 COM `IWICImagingFactory`（WIC，含 `System.Photo.Orientation` 旋轉、`IWICBitmapScaler` 縮放與 `IWICFormatConverter` 格式轉換）。
- **快取鍵與安全邊界**：以 `BLAKE3(relative_path, size, modified_at, variant, profile)` 產生固定長度檔名存於 `.cadris/thumbnails/`（`Original` 衍生預覽版本鍵為 `original-v3`），檔案異動時自然失效；寫入與讀取前皆透過 `ensure_safe_cache_directory` 驗證目錄與快取檔非符號連結，快取命中時以檔頭魔術位元組快速驗證，且 60 秒內不重複寫入檔案修改時間。
- **三種預覽規格**：
  - `grid`：圖庫格點縮圖（依速度／平衡／品質模式調整長邊尺寸）。
  - `detail`：比較檢視用中大型衍生預覽。
  - `original`：單張檢視優先直接提供 JPEG / PNG / WebP 原檔；TIFF、HEIC 與 RAW 則產出最高可用解析度的衍生預覽（不透明影像採高品質 JPEG Quality 95 並完整保留 ICC，僅含實質 Alpha 透明通道時使用 PNG，大幅提升 1:1 開圖速度並減少快取佔用）。
- **LRU 修剪**：超過容量上限（預設 2 GB）時，依檔案最後存取／修改時間移除最舊項目，略過進行中的暫存檔與剛生成的受保護檔案。

## 可攜式圖庫與交接

- `core/portable.rs` 的 LibraryLocation 集中解析媒體根目錄和圖庫狀態目錄。直接連接的磁碟使用圖庫根目錄下的 `.cadris`。現階段拒絕已辨識的 Windows 網路磁碟、macOS 遠端卷與 Linux SMB／NFS。未來 NAS 的媒體根目錄可依本機掛載位置指定，資料庫應交由本機或單一服務管理。詳見[可攜式圖庫規劃](portable-review-plan.md)。
- `portable_library` 保存圖庫 ID、交接修訂及未正常關閉標記。`portable_photos` 為各相對路徑分配隨機照片 ID，另記錄可取得的完整 BLAKE3。無變動檔案沿用索引。遇到改名或移動，取樣只用來尋找候選，唯一候選且有舊完整雜湊可核對才自動移轉。從舊版帶入的取樣紀錄不足時需人工確認。
- `update_review_session` 可附帶 device 和 workspace。後端在同一筆交易中保存工作階段、當前照片 ID 和帶版本的顯示設定至 `portable_resume`。讀取時以照片 ID 反查路徑。一般設定使用本機顯示名稱，不自動讀取主機名稱或帳號。暫停或尚未選擇接續方式時不以首頁位置覆蓋原紀錄。
- 資料庫升級前透過 SQLite 備份介面在相同資料目錄保存一致性副本。開啟圖庫持有 `review.lock` 的作業系統鎖，正常交接前停止接收新任務並等待背景工作、預覽讀取與縮圖完成。檢查圖庫目錄身分、執行 WAL checkpoint、停止檔案監看、釋放預覽授權及關閉連線。失敗需重試，成功也須另由作業系統退出磁碟。

## 客戶交付與重試

- `core/delivery.rs` 將精選複製與挑片包的選取快照寫入 `delivery_batches` 和 `delivery_items`。以圖庫內照片識別碼、摘要及相對路徑為準，每次寫入都從使用者本次指定的位置開始。批次只有單一執行者，未結案工作顯示為已中斷。
- `core/proofing.rs` 將預覽暫存在狀態目錄的 `delivery-previews`，完成後清除本次使用的快取。重新開啟先檢查原檔和預覽摘要。另存批次建立新的挑片包身分，舊包的回覆仍能對應。
- `core/replies.rs` 根據 `proof_items` 和 `client_replies` 比對，交易前後核對預覽版本。採用透過 `write_edits` 共用審片歷程及 Finder 排程，`adoption_undo` 只保存每包最後一次採用的前後值。復原匯入與復原採用分開操作。
- [v1.8.0 設計與驗收](v1.8.0-client-delivery.md)說明換機、恢復與未來 NAS 的儲存邊界。

## 資料庫與圖庫安全性

- 每個照片資料夾內的 `.cadris/manifest.sqlite` 使用 SQLite WAL 模式（目前 schema 版本為 16，含 `gps_lat`、`gps_lon`、`gps_place`），保存照片索引（含 `color_space`、`af_points_json`、`focus_mode`、`shutter_count`、`film_simulation`）、全文搜尋表、旗標、星等、色彩標籤、單張備註、關鍵字與 IPTC 編目（`keywords_json`、`iptc_json`）、決策歷程、工作階段（含上次篩選條件 `active_filter`）、快照、連拍最佳照片、AI 分析結果快取（`ai_assistance_cache`）、選配離線 `f16` SigLIP 2 語意向量（`ai_semantic_embeddings`）、人物聚類與 `f16` 人臉向量（`person_clusters`、`face_embeddings`）、路徑遷移衝突、預覽失敗紀錄與原生同步佇列（含 `color_label`）。
- **廣色域 ICC 完整保留**：`thumbnails/decode.rs` 在透過 Rust 解碼或 RAW 內嵌預覽重編 JPEG／PNG 縮圖時，會讀取來源 `icc_profile` 並原樣寫入輸出編碼器（`set_icc_profile`），讓 macOS WKWebView（ColorSync）與 Windows WebView2 精準呈現 Display P3／Adobe RGB 照片。
- **非破壞性與安全防護**：核心流程永不移動、重新命名或刪除原始照片檔案；清除快取只會移除 `.cadris/thumbnails/`，不會動到 `manifest.sqlite` 或原始照片。所有外部開啟與資料夾定位在 Windows 採原生 Win32 API（`ShellExecuteW`／`SHOpenFolderAndSelectItems`）避免命令注入；`.cadris/thumbnails`、XMP 合併、Copy Picks 與報表匯出皆檢查符號連結逃逸；語意向量載入設 100,000 筆上限、驗證有限浮點數，超大圖庫分群改採線性滑動視窗並限制查詢長度（512 字元）。
- **交付已審項目**　以目前圖庫索引與決定表的交集為準，只處理保留及淘汰。Windows 手動同步時建立 `explorer_links` 表，記錄分類、檔名及 BLAKE3 摘要。捷徑不覆寫同名檔，所有新捷徑處理成功後才清除符合紀錄與摘要的舊捷徑。macOS 手動同步與背景佇列共用寫入鎖，手動同步另將星等寫成 `Cadris: ★` 至 `Cadris: ★★★★★`，零星則移除星等標籤。
- **macOS Finder 標籤同步**：透過 `xattr` 讀寫 `com.apple.metadata:_kMDItemUserTags`（binary plist），透過 `native_sync_queue` 非同步單次合併寫入 `Cadris: Keep/Reject` 與 `Cadris: Red/Yellow/Blue/Purple` 標籤並完整保留其他既有標籤。失敗項目留在佇列供重試或修復。

## 測試與品質把關

| 層級 | 指令 | 驗證範圍 |
|---|---|---|
| 主題與樣式檢查 | `pnpm test:contrast` | 驗證八套主題文字／強調色對比度 ≥ 4.5:1、無未定義 CSS 變數與主題外硬編碼色碼 |
| 前端型別與打包 | `pnpm build` | TypeScript strict 檢查與 Vite 正式建置 |
| 前端單元測試 | `pnpm test` | Vitest（Node 與 jsdom 環境）驗證 RAW 配對、連拍分組、多選、快取鍵、影像診斷、縮圖排程器與關鍵元件 |
| 瀏覽器流程測試 | `pnpm test:e2e`（另於 macOS CI 以 `CADRIS_WEBKIT=1` 執行 WebKit 檢核） | Playwright 模擬 Tauri IPC 驗證鍵盤工作流、單張 1:1 縮放與 Retina 截圖像素清晰度、曝光／峰值疊層、AI 批次預覽、交付對話框與響應式版面 |
| Rust 靜態與單元測試 | `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` | SQLite Schema v16（含色彩空間、AF／MakerNotes、離線 GPS 座標／地點、IPTC 關鍵字、AI 快取、`f16` 語意與人臉向量、VIP 人物聚類）、HTTP `206 Range` 影片串流、離線 GPS 反向地理編碼、浮水印客戶挑片包（XSS 安全跳脫與單檔／目錄封裝）、路徑與符號連結安全、快取修剪、`original-v3` JPEG 95＋ICC、純 Rust `jxl-oxide` 與 `rawler` 真 RAW 感測器直方圖、多卡雙備份 BLAKE3／配對保護與 `watcher.rs` 寫入穩定性檢查、四大家 MakerNotes 與旋轉校正、Canon CR3／RAF／TIFF 預覽、macOS `ImageIO`、Windows WIC、`quick-xml` 完整 IPTC XMP 合併、Copy Picks、ONNX 推論與 MIDI 訊息解析 |
| CI 與三平台發行統一管線 | `.github/workflows/ci.yml` | 單一工作流程僅於 `master` push、pull request 與手動觸發執行（不重複監聽 tag push），自動檢查三檔版本一致性與遠端標籤，通過前端、Rust、相依套件稽核與 macOS WebKit Retina 檢查；偵測到新版本號時於同一輪直接產出 macOS（`.dmg`／`.app.tar.gz`）、Windows（`.msi`／NSIS `.exe`）、Linux（`ubuntu-24.04` `.AppImage`／`.deb`）、條件式簽章 `latest.json` 與 `SHA256SUMS.txt`，並自動建立標籤與公開 GitHub Release |
| 發行前實機驗收 | 見 [release-smoke-test.md](release-smoke-test.md) | 實體 macOS／Windows 封裝程式與真實 JPEG / HEIC / RAW 測試圖庫驗證 |

## v1.9.0 交接與副本證據

- 圖庫沿用 schema 16。開庫時在連線內記住先前的 dirty 和既有 Finder 佇列修訂。關閉時把交接裝置別名和時間寫到對應修訂，讀取只採用吻合的修訂。圖庫識別和本機掛載身分分開比較，外部狀態需在本機重查。
- `handoff.rs` 以決定交易內的暫存觸發器建立持久 XMP 待辦，重試時依來源身分、附件路徑、摘要及修訂核對。配對合併沿用 `export.rs`。Finder 和檔案總管的預覽及確認共用 `review_delivery.rs`。清單摘要用於偵測變化，不作為發行者簽章。
- `ingest/history.rs` 將本機完成清單與未完成日誌分開保存。核對來源可以是本機清單、已開啟圖庫中的精選交付或外部唯讀清單。後者捨棄傳入的磁碟繫結，只能讀取本次明確選取的目的地。補缺採用單次確認，重新計算內容、可用空間及裝置身分，寫入暫存檔、驗證、排他發布並回讀。
- NAS 擴充沿用 `LibraryLocation.media` 與 `state` 的分離，清單內的相對目標經 `choose`、`root_path` 與 `browse::resolve` 解析。本版只有本機圖庫後端。未來唯讀媒體的裝置繫結須由本機解析，不能用共享路徑取代正式資料庫。離線需回報未檢查，不能轉成缺檔或觸發補傳。
