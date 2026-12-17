# Cadris 備份工作區雙欄 Finder 改版規劃書

> **狀態**：Phase 1–4 已實作並加入自動化驗收。實體卡與各平台安裝測試見 [實機清單](release-smoke-test.md)。
> **目標版本**：`v1.4.0`（依 `docs/versioning.md`，屬向下相容之顯著工作流與介面升級，判定為 `MINOR`）
> **建立日期**：2026-12-17  
> **相關模組**：`src/components/ingest/`、`src/hooks/useIngest.ts`、`src-tauri/src/core/ingest/`、`src-tauri/src/commands/ingest.rs`

---

## 一、背景與改版目標

現行記憶卡備份工作區（`IngestWorkspace.tsx`）採「左側來源側邊欄 ＋ 右側長表單設定堆疊 ＋ 底部 60 筆純文字 Dry-Run 表格」排列，在實務拍攝現場有以下痛點：

1. **檔案結構不夠直觀**：無法像雙視窗 Finder 一樣直接對照「記憶卡內有哪些資料夾／照片」與「目的地硬碟裡已經有哪些舊檔、這次新檔會落在哪個資料夾」。
2. **多資料夾記憶卡／硬碟難以聚焦**：當卡片（如 `100MSDCF`、`101MSDCF`、多日混拍）或目的地 SSD 已有數十個日期資料夾時，缺乏一鍵「只看今日／指定日期」的過濾與空資料夾自動隱藏機制。
3. **進階設定佔據過多可視空間**：多數日常備份只需沿用上次設定或預設集，卻有 70% 畫面被命名規則、對時與校驗表單佔滿。
4. **無法細粒度挑選單一資料夾或部分檔案**：目前只能整張卡勾選，無法直接在來源瀏覽器裡勾選或排除特定子資料夾／單張照片。

本規劃將備份頁面重構為 **左右並排雙欄 Finder 介面**，在完整保留 Cadris 既有核心能力（多卡並行讀取、主／副雙寫、RAW+JPG+XMP 同號配對保護、BLAKE3 回讀校驗、多機時差校正、ASC MHL / Markdown 報表）的前提下，大幅提升可視化直覺度與多資料夾情境的操作效率。

---

## 二、設計決策總覽（`/grill-me` 對齊定案）

| # | 設計議題 | 定案決策 | 關鍵理由 |
|---|---|---|---|
| 1 | **左右兩欄角色** | **左欄＝來源（記憶卡／來源資料夾）**；**右欄＝目的地（磁碟既有檔案 ＋ 本次待寫入虛擬預覽疊加）** | 最符合攝影師「左來源 → 右目標」直覺，且在按開始前即可看清落地後的實際資料夾樣貌。 |
| 2 | **日期篩選語意** | **所見即所得（WYSIWYG）**：啟用「今日」或「指定日期」時，**同時限定顯示與實際備份範圍**，頁尾清楚標示條件與略過數 | 避免「畫面只看到今日、按下卻把整張卡舊照全拷貝」的認知落差。 |
| 3 | **日期篩選呈現與空夾處理** | 頂部提供 `全部 / 今日 / 指定日期`（含卡片偵測日期快選 chips 與日曆）；啟用時**左右兩欄同步自動隱藏沒有符合照片的資料夾** | 解決多資料夾記憶卡與硬碟雜訊問題，一秒聚焦當日作業。 |
| 4 | **Finder 內部瀏覽模式** | 上方麵包屑路徑列 ＋ 可點進去的資料夾列表；支援切換 **詳細清單（預設）** 與 **縮圖網格（懶載入預覽）** | 預設清單兼顧讀卡速度與 EXIF／大小／狀態資訊；需要看圖確認時一鍵切換縮圖。 |
| 5 | **左欄選擇粒度** | 預設全選符合條件之檔案；支援在左欄直接勾選／取消**資料夾（三態）或個別檔案**，且具相同 `pairKey` 的 **RAW+JPG+Sidecar 自動聯動** | 滿足局部補備份需求，同時防止不小心拆散 RAW 與 JPG 配對。 |
| 6 | **進階規則與預設集位置** | 精簡頂部工具列（日期篩選＋命名／分類快選＋檢視切換）＋ **右側可收合「備份規則與進階設定」抽屜（預設收合）** | 讓雙欄 Finder 佔據 80%+ 視窗面積，進階規則隨按即開、不影響主視角。 |
| 7 | **多卡與主／副目的地切換** | 左欄標頭放多卡切換列（核取框控制參與備份＋點選切換檢視「全部已選卡」或單一卡片）；右欄標頭放「主目的地 / 副目的地」分頁＋各自剩餘空間條＋「選資料夾 / + 新建資料夾」 | 完整保留多卡同時備份與異地雙寫，同時維持雙欄清爽不擁擠。 |
| 8 | **目的地掃描效能策略** | **單層按需讀取（Lazy Directory Listing）**：只讀當前展開層級，絕不遞迴掃描整顆大容量硬碟；日期篩選時優先顯示「當日虛擬目標夾」＋「名稱含該日或修改於該日的既有夾」，並附一鍵「顯示全部既有資料夾」 | 即使目的地是 10 TB NAS 或含數萬舊照的 SSD 仍保持毫秒級響應。 |
| 9 | **執行中與完成後體驗** | 開始備份後**保留雙欄 Finder**，上方展開精簡即時進度條與各卡速度；完成後右欄自動重讀磁碟，原本「待寫入」即時轉為磁碟實際檔案，並提供一鍵切換「本次結果與報表」面板 | 視覺連續不跳頁，完成當下直接在右欄確認落地檔案。 |
| 10 | **部分備份退卡防呆** | 啟用日期篩選或手動取消部分檔案時，停用 `autoEject`；通過回讀校驗後僅顯示警示樣式「退出記憶卡（部分備份：尚有 N 檔留於卡內，切勿格式化）」；唯有全卡 100% 檔案通過回讀校驗才顯示綠色「全卡已驗證可安全退卡」 | 嚴守 `cadris-backup-integrity` 不變量，杜絕攝影師誤將部分備份記憶卡格式化。 |

---

## 三、介面佈局與視覺規格

### 3.1 線框結構

```text
┌──────────────────────────────────────────────────────────────────────────────────┐
│ 頂部工具列                                                                        │
│ [日期: 全部 | 今日 | 指定日期▾] [2026-12-17 (142)] [2026-12-15 (88)]               │
│                                     [命名▾] [分類▾] [清單|縮圖] [⚙ 備份規則 (收合)] │
├────────────────────────────────────────┬─────────────────────────────────────────┤
│ (執行中展開) 即時進度條：總進度 48% · 412 MB/s · 剩餘 14 秒 · 各卡進度小條 [取消]   │
├────────────────────────────────────────┼─────────────────────────────────────────┤
│ 左欄：來源（記憶卡 / 資料夾）            │ 右欄：目的地（既有檔案 ＋ 待寫入預覽）     │
│ [☑ 卡A] [☑ 卡B] [全部已選] [+資料夾][↻] │ [主目的地 ●] [副目的地] [選擇…] [+新建夾] │
│ 空間／掃描摘要：已選 140 / 142 檔        │ 空間條：需 4.7 GB / 可用 412 GB           │
│ 麵包屑：卡A ▸ DCIM ▸ 100MSDCF           │ 麵包屑：WorkSSD ▸ 2026-12-17              │
│ ────────────────────────────────────── │ ─────────────────────────────────────── │
│ ☑ 📁 100MSDCF       140/142 檔  4.7 GB │ 📁 2026-12-17   [既有 ＋ 待寫入 140 檔]   │
│ ☑ 🖼 DSC00101.ARW   10:12:04  48 MB 備份│ 📄 20261217_101204.ARW  48 MB [待寫入]  │
│ ☑ 🖼 DSC00101.JPG   10:12:04   8 MB 配對│ 📄 20261217_101204.JPG   8 MB [待寫入]  │
│ ☐ 🖼 DSC00102.ARW   10:13:20  47 MB 未選│ 📄 20261217_090011.ARW  46 MB [磁碟已有]│
│                                        │ [顯示全部既有資料夾 (隱藏 18 個他日資料夾)] │
├────────────────────────────────────────┴─────────────────────────────────────────┤
│ 右側可收合抽屜（開啟時覆蓋或推擠右緣 360px）：                                      │
│  • 工作流預設集（套用 / 儲存 / 刪除）                                              │
│  • 命名與子資料夾進階設定（前綴、案名、流水號位數與起號、副檔名大小寫、自訂 Token）   │
│  • 多機時差校正（Clock Sync：參考照自動計算、依機身或卡片微調秒數）                 │
│  • 校驗等級（ReadBack / StreamHash / SizeOnly）與媒體／去重／HDD／自動退卡開關     │
├──────────────────────────────────────────────────────────────────────────────────┤
│ 頁尾列：已套用「今日 2026-12-17」（略過他日 380 檔）· 已選 140 檔（4.7 GB）          │
│                                         [本次結果與報表]  [開始備份 (140 檔)]      │
└──────────────────────────────────────────────────────────────────────────────────┘
```

### 3.2 視覺與主題規範

- **色彩與對比**：所有背景、邊框、狀態徽章（`待寫入`、`磁碟已有`、`已備份略過`、`雙卡槽去重`、`防碰撞改名`、`未選取`、`部分備份警示`）一律使用 `src/styles/App.css` 既有 CSS 變數（`--surface`、`--panel`、`--accent`、`--success`、`--warning`、`--danger`、`--border`），禁止硬編碼色碼，確保 8 套主題全數通過 `pnpm test:contrast`。
- **虛擬預覽與實體檔案區隔**：右欄中「本次待寫入」的虛擬資料夾與檔案以柔和虛線左框（`--accent`）與 `待寫入` 膠囊標記呈現；磁碟既有檔案以一般實線與 `磁碟已有`（低彩度 `--quiet`）呈現，一眼即可分辨新舊。
- **響應式與捲動獨立性**：左右兩欄各自擁有獨立垂直捲動容器（`min-height: 0; overflow: auto;`），在 `960×640` 最小視窗尺寸下亦不產生整頁雙重捲軸；窄視窗（`< 900px`）時規則抽屜改以滑入覆蓋層呈現並加上 `data-glass-host=""`。

---

## 四、核心互動與狀態規則

### 4.1 日期篩選規則

- **篩選模式**：
  - `all`：顯示並納入所有掃描到的媒體檔案。
  - `today`：以本機系統今日日期（`YYYY-MM-DD`）作為篩選條件。
  - `date`：由使用者從日曆輸入或「卡片偵測日期快選 chips（如 `2026-12-17 (142)`、`2026-12-15 (88)`）」選取單一日期 `YYYY-MM-DD`。
- **日期判定基準**：沿用 `planner.rs` 既有時間優先順序——先取校正後拍攝時間（EXIF `DateTimeOriginal` 套用多機時差偏移後之 `YYYY-MM-DD`），無 EXIF 拍攝時間時退回檔案修改日期（`modified_at` 轉本機日期）。
- **左欄空資料夾隱藏**：啟用 `today` 或 `date` 時，任何遞迴下層符合檔案數為 `0` 的資料夾自動隱藏；若使用者目前正停留在被隱藏的子資料夾內，麵包屑自動退回最近的仍可見父層（或根目錄）。
- **右欄既有資料夾過濾**：
  - 一定顯示「包含本次待寫入檔案的虛擬／既有資料夾」；
  - 磁碟既有資料夾僅在「資料夾名稱包含 `YYYY-MM-DD` 或 `YYYYMMDD`」或「資料夾最後修改日期等於目標日期」時預設顯示；
  - 若有被隱藏的他日既有資料夾，於右欄底部提供切換按鈕「顯示全部既有資料夾（隱藏 N 個）」。

### 4.2 左欄手動勾選與 `pairKey` 聯動

- 以「排除清單（`excludedFileKeys: Set<string>`，鍵值格式 `${sourceId}::${relativePath}`）」表達取消勾選，確保預設狀態（空集合）即全選所有符合日期篩選的檔案。
- **單檔勾選／取消**：點擊某檔案核取框時，同步套用至同 `sourceId` 下具有相同 `pairKey` 的所有配對檔案（例如 `DSC00101.ARW`、`DSC00101.JPG`、`DSC00101.XMP`），並在清單中顯示 `RAW+JPG` 配對徽章與 tooltip 提示。
- **資料夾勾選／取消（三態）**：
  - 若該資料夾下所有符合日期條件的檔案皆已勾選 → `checked`；
  - 全部未勾選 → `unchecked`；
  - 部分勾選 → `indeterminate`（點擊後切換為全選該資料夾）。
- **切換來源或日期篩選時**：清空或僅保留仍存在於新掃描結果中的排除項，避免幽靈排除殘留。

### 4.3 縮圖檢視（懶載入）與效能護欄

- 僅在該欄切換為「縮圖網格」時，透過 `IntersectionObserver` 只針對可視範圍內的檔案按需請求縮圖。
- 不直接開放任意絕對路徑給 `cadris-photo://`；透過既有 `PreviewState` 註冊受限唯讀預覽 token（僅允許目前掃描過的來源檔案或目前瀏覽的目的地檔案，限 `ThumbnailVariant::Grid`），並遵循 `cadris-loupe-gpu` 與 `cadris-image-performance` 的路徑安全與記憶體預算規範。
- 備份執行中（`running === true`）暫停新的記憶卡縮圖解碼，避免與備份 I/O 爭搶讀卡頻寬。

### 4.4 執行中、完成與安全退卡防呆

- **執行中**：頂部展開即時進度條（總進度、速度、ETA、各卡進度條、「切回選片（背景執行）」、「安全取消」），鎖定勾選、日期篩選與規則修改，保留雙欄唯讀檢視。
- **完成後**：
  - 右欄自動呼叫單層目錄重讀，剛寫入成功的檔案立即由虛擬「待寫入」轉為實體「磁碟已有」；
  - 頂部／頁尾提供「本次結果與報表」切換按鈕，展開完整 KPI、各目的地明細、失敗清單與「僅補傳失敗目的地」、ASC MHL / Markdown 匯出及「開啟主目的地進入選片」。
- **部分備份防呆（遵循 `cadris-backup-integrity`）**：
  - 若任一張來源卡在規劃階段有檔案因「日期篩選」或「手動取消勾選」而被排除（`unselected_count > 0`），該卡標記為 **部分備份**：
    1. 後端強制禁止對該卡執行 `auto_eject`；
    2. `safe_to_eject_sources` 僅收錄「全卡無遺漏且全目的地通過 `ReadBack` 校驗」的卡片；
    3. 新增 `partial_verified_sources: HashMap<String, usize>`（`source_id -> 未備份剩餘檔數`），唯有勾選檔案全數通過 `ReadBack` 校驗且無失敗、無取消、無警告時才收錄；
    4. 前端對 `partial_verified_sources` 顯示橘黃警示按鈕：`退出記憶卡（部分備份：尚有 N 檔留於卡內，切勿格式化）`，點擊前於提示文字再次明確告知不可直接格式化。

---

## 五、後端 Rust 契約與型別設計

所有型別與命令變更須同步更新 `src-tauri/src/lib.rs`、`src/lib/tauriApi.ts`、`src/types/ingest.ts` 與 `docs/architecture.md`，並通過 `pnpm test:contracts`。

### 5.1 既有結構擴充（`src-tauri/src/core/ingest/types.rs`）

1. **新增日期篩選與日期彙總型別**：
   ```rust
   #[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
   #[serde(tag = "mode", rename_all = "camelCase")]
   pub enum IngestDateFilter {
       All,
       SpecificDate { date: String }, // "YYYY-MM-DD"
   }

   #[derive(Clone, Debug, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct IngestDateBucket {
       pub date: String,       // "YYYY-MM-DD"
       pub file_count: usize,
       pub total_bytes: u64,
   }

   #[derive(Clone, Debug, Serialize, Deserialize)]
   #[serde(rename_all = "camelCase")]
   pub struct IngestBrowseFile {
       pub source_id: String,
       pub relative_path: String,
       pub file_name: String,
       pub extension: String,
       pub media_kind: IngestMediaKind,
       pub is_raw: bool,
       pub size: u64,
       pub modified_at: u64,
       #[serde(skip_serializing_if = "Option::is_none")]
       pub captured_date: Option<String>,    // "YYYY-MM-DD"
       #[serde(skip_serializing_if = "Option::is_none")]
       pub captured_display: Option<String>, // "YYYY-MM-DD HH:MM:SS"
       pub pair_key: String,
       #[serde(skip_serializing_if = "Option::is_none")]
       pub health_warning: Option<String>,
   }
   ```
2. **`IngestScanResult` 擴充**：
   - `pub available_dates: Vec<IngestDateBucket>`（依日期新到舊排序，供頂部快選 chips 使用）
   - `pub files: Vec<IngestBrowseFile>`（輕量掃描檔案清單，供前端 `ingestTree.ts` 即時建構左欄 Finder 資料夾樹與配對勾選，不暴露絕對路徑以外的多餘內部欄位）
3. **`IngestPlanRequest` 擴充（向下相容預設值）**：
   - `#[serde(default)] pub date_filter: Option<IngestDateFilter>`（`None` 或 `All` 代表不限日期）
   - `#[serde(default)] pub excluded_keys: Vec<String>`（格式 `${source_id}::${relative_path}`）
4. **`IngestPlanSummary` 擴充**：
   - `pub excluded_date_count: usize`（因日期篩選略過的檔數）
   - `pub excluded_manual_count: usize`（因手動取消勾選略過的檔數）
   - `pub planned_folders: Vec<IngestPlannedFolderSummary>`（每個虛擬目標目錄的待寫入檔數與大小，避免超過 `PREVIEW_LIMIT = 300` 時右欄目錄統計失準）
5. **`IngestJobResult` 擴充**：
   - `pub partial_verified_sources: HashMap<String, usize>`（通過回讀校驗但卡內仍有未選檔案之 `source_id -> remaining_count`）

### 5.2 新增 Tauri IPC 命令（`src-tauri/src/commands/ingest.rs`）

1. **`list_ingest_directory_entries(root_path: String, relative_dir: String) -> Result<IngestDirectoryListing, String>`**
   - 單層唯讀讀取指定目錄（不遞迴）。
   - 安全防線：以 `canonicalize(root_path)` 驗證根目錄存在且為目錄；以 `validate_relative_path` 驗證 `relative_dir` 無 `..`、絕對路徑或控制字元；對目標目錄與條目使用 `symlink_metadata` 並確認解析路徑仍位於 `canonical_root` 內（防符號連結逃逸）。
   - 忽略隱藏系統檔（`.DS_Store`、`Thumbs.db`、`.cadris-ingest-ledger.json`、`.cadris-part-*` 暫存檔）。
   - 回傳 `{ currentRelative, exists, entries: Vec<IngestDirEntry> }`，排序為「資料夾優先（字母序）→ 檔案（字母序）」。
2. **`create_ingest_subfolder(root_path: String, relative_dir: String, folder_name: String) -> Result<String, String>`**
   - 供右欄 Finder 點擊「+ 新建資料夾」使用。
   - 以既有 `sanitize_segment` 驗證名稱（擋下保留名 `CON`/`NUL`、路徑分隔符與空白），檢查 `symlink_metadata` 拒絕覆寫既有檔或符號連結後以 `fs::create_dir` 建立單層目錄，回傳新建相對路徑。
3. **`ingest_preview_url(source_path: String) -> Result<Option<String>, String>`**（供縮圖檢視按需呼叫，或批次版 `ingest_preview_urls`）
   - 僅接受屬於目前活躍 `CachedScan` 來源檔案或已授權目的地目錄下的圖片檔，產生 `ThumbnailVariant::Grid` 並透過 `PreviewState` 發放帶 token 的 `cadris-photo://` URL。

---

## 六、前端元件架構與模組拆解

為避免 `IngestWorkspace.tsx` 過度膨脹（目前 1,087 行），重構時依職責拆分為單一功能模組：

| 檔案路徑 | 職責 |
|---|---|
| `src/lib/ingestTree.ts` | **純函式引擎**：將 `IngestBrowseFile[]` 與 `IngestPlanPreviewItem[]` 轉為左欄資料夾樹與右欄合併清單（實檔 ＋ 虛擬待寫入）；實作日期過濾、空資料夾隱藏、三態資料夾核取計算、`pairKey` 聯動勾選、右欄既有夾日期比對。可直接以 Vitest 完整覆蓋。 |
| `src/components/ingest/IngestWorkspace.tsx` | 頂層工作區容器：頂部工具列（日期篩選 chips＋快選命名／分類＋檢視模式＋規則抽屜切換）、即時進度條、左右雙欄容器與頁尾摘要／開始按鈕。 |
| `src/components/ingest/IngestSourcePane.tsx` | 左欄來源 Finder：多卡切換與勾選列、麵包屑導覽、資料夾／檔案清單與懶載入縮圖網格、三態核取框與 `pairKey` 提示。 |
| `src/components/ingest/IngestDestinationPane.tsx` | 右欄目的地 Finder：主／副目的地分頁與空間條、選擇目錄與新建子資料夾、麵包屑、單層實檔與虛擬預覽合併清單、「顯示全部既有資料夾」切換。 |
| `src/components/ingest/IngestRulesDrawer.tsx` | 右側可收合抽屜：預設集 CRUD、完整命名／子資料夾樣板與 Token、多機 Clock Sync、校驗等級與媒體／去重／HDD／自動退卡開關。 |
| `src/components/ingest/IngestActivityPanel.tsx` | 本次結果與報表檢視：KPI 卡片、各目的地統計、失敗清單與局部補傳、全卡安全退卡／部分備份警示退卡、ASC MHL & Markdown 報表匯出、開啟主目的地進入選片。 |
| `src/hooks/useIngest.ts` | 擴充狀態管理：`dateFilter`、`excludedKeys`、`activeSourceView`、`activeDestRole`、`sourceCwd`、`destCwd`、`destListing`、`viewStyle`（`list`/`grid`）、`rulesDrawerOpen`、`showAllDestFolders`，並於任務完成後自動刷新 `destListing`。 |

---

## 七、分階段實作路線與驗收測試

### Phase 1：Rust 後端契約、日期／手動篩選與目錄瀏覽 IPC
- 擴充 `types.rs`、`planner.rs`、`engine.rs`、`commands/ingest.rs`、`lib.rs`。
- 在 `src-tauri/src/core/ingest/tests.rs` 新增回歸測試：
  1. `date_filter_restricts_plan_and_locks_auto_eject_as_partial_backup`
  2. `manual_exclusion_respects_selected_subset_and_reports_remaining_count`
  3. `list_ingest_directory_entries_blocks_traversal_and_symlinks`
  4. `create_ingest_subfolder_sanitizes_and_rejects_existing_targets`
- 驗證：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。

### Phase 2：前端純邏輯與契約對齊
- 更新 `src/types/ingest.ts`、`src/lib/tauriApi.ts`、`docs/architecture.md`。
- 實作 `src/lib/ingestTree.ts` 與 `src/lib/ingestTree.test.ts`（覆蓋日期過濾、隱藏空資料夾、三態勾選、`pairKey` 聯動、右欄實檔＋虛擬項合併與日期匹配）。
- 驗證：`pnpm test:contracts`、`pnpm test src/lib/ingestTree.test.ts`。

### Phase 3：雙欄 Finder UI、可收合抽屜與樣式無障礙
- 拆出並實作 `IngestSourcePane`、`IngestDestinationPane`、`IngestRulesDrawer`、`IngestActivityPanel`，重組 `IngestWorkspace` 與 `useIngest`。
- 補齊 `src/styles/App.css` 雙欄 Finder、虛擬項目左框、抽屜與響應式樣式（全 CSS 變數）。
- 驗證：`pnpm test:contrast`、`pnpm test`、`pnpm build`。

### Phase 4：E2E 與實機驗收（發布 `v1.4.0`）
- 更新 `e2e/mockTauri.ts` 與 `e2e/ingest.spec.ts`，涵蓋雙欄導覽、日期切換隱藏空夾、資料夾／單檔勾選聯動、規則抽屜開關、備份後右欄即時轉實檔與部分備份退卡警示。
- 依 `cadris-backup-integrity` 與 `cadris-native-platform` 核對 macOS / Windows / Linux 行為，升版至 **`v1.4.0`（`MINOR`）** 並撰寫 `docs/release-notes/v1.4.0.md`。

---

## 八、邊界條件與風險對照

| 風險點 | 防護措施 |
|---|---|
| 超過 `PREVIEW_LIMIT`（300 筆）時右欄虛擬資料夾顯示不全 | 後端 `IngestPlanSummary` 另回傳完整 `planned_folders` 摘要，並支援針對當前右欄展開目錄按需拉取該資料夾內的虛擬項列表。 |
| 縮圖網格在慢速 SD 卡上拖慢掃描或備份 | 預設採「詳細清單」；縮圖僅於使用者主動切換且進入可視區域時懶載入，並在備份執行期間暫停新解碼。 |
| 目的地硬碟有符號連結指向磁碟外敏感路徑 | `list_ingest_directory_entries` 與 `create_ingest_subfolder` 一律 `canonicalize` ＋ `starts_with` ＋ `symlink_metadata` 嚴格阻擋。 |
| 攝影師在「今日」模式備份完後誤直接格式化記憶卡 | 部分備份時強制關閉 `autoEject`，且退卡按鈕改為醒目警示色並明確顯示「尚有 N 檔留於卡內，切勿格式化」。 |
| 使用者開啟多機時差校正改變照片歸屬日期 | `available_dates` 與日期篩選一律套用校正後的拍攝時間，調整時差後自動重算日期分組與預覽。 |
