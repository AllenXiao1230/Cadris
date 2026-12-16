# Cadris 開發、技術規格與建置指南

本文件收錄 Cadris 的完整技術規格、資料結構、快捷鍵對照、開發環境設定、驗證指令與三平台建置流程。若想快速了解產品定位與使用方式，請見 [README.md](../README.md)。

---

## 目錄

- [開發環境需求](#開發環境需求)
- [取得與啟動](#取得與啟動)
- [驗證與品質檢查](#驗證與品質檢查)
- [建置桌面程式](#建置桌面程式)
- [專案結構](#專案結構)
- [技術規格與平台差異](#技術規格與平台差異)
- [資料儲存與備份機制](#資料儲存與備份機制)
- [完整快捷鍵對照](#完整快捷鍵對照)
- [疑難排解與已知限制](#疑難排解與已知限制)

---

## 開發環境需求

- Git 與此 repository 的存取權限。
- **Node.js**：22.x 最新修補版本或較新相容版本（CI 使用 Node.js 22）。
- **pnpm**：11.x，與 [ci.yml](../.github/workflows/ci.yml) 一致（安裝參考 [pnpm 官方文件](https://pnpm.io/installation)）。
- **Rust**：stable 工具鏈與 Cargo；品質檢查另需 `rustfmt`、`clippy` 與 `cargo-audit`。
- **Python（選用，供 Graphify 索引）**：Python 3.12–3.14 虛擬環境 `.venv` 安裝 `graphifyy==0.9.130`（見 [AGENTS.md](../AGENTS.md)）。
- **macOS**：Xcode Command Line Tools。
- **Windows**：Microsoft C++ Build Tools「使用 C++ 的桌面開發」工作負載、Windows SDK、Microsoft Edge WebView2 Runtime、Rust MSVC 工具鏈。
- **Linux（Ubuntu 24.04）**：`libgtk-3-dev`、`libwebkit2gtk-4.1-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev`、`patchelf`、`xdg-utils`、`libfuse2t64`。

完整平台前置請參考 [Tauri v2 Prerequisites](https://v2.tauri.app/start/prerequisites/)。Rust 端使用隨套件編譯的 SQLite（`rusqlite` bundled），無需外部資料庫服務。

---

## 取得與啟動

```sh
git clone https://github.com/AllenXiao1230/Cadris.git
cd Cadris
pnpm install --frozen-lockfile
pnpm tauri dev
```

第一次啟動會編譯 Rust 相依套件。Tauri 會自動啟動前端開發伺服器（`http://127.0.0.1:1420`）並開啟桌面視窗，不需另外執行 `pnpm dev`。若只需調整純前端介面，可執行 `pnpm dev`（瀏覽器環境不含 Tauri 原生檔案與 SQLite 功能）。

---

## 驗證與品質檢查

### 前端、契約與瀏覽器 E2E

```sh
pnpm test:contrast
pnpm test:contracts
pnpm build
pnpm test
pnpm exec playwright install chromium
pnpm test:e2e
```

- `pnpm test:contrast`：驗證 8 套主題 × 8 組色彩對比（`scripts/check-theme-contrast.mjs`）。
- `pnpm test:contracts`：驗證 80 個 Rust `#[tauri::command]`、12 個 `cadris://` 事件與前後端參數鍵名契約（`.agents/skills/cadris-tauri-contracts/scripts/check.mjs`）。
- `pnpm test`：以 Vitest 執行核心邏輯（Node）與元件（jsdom）單元測試（`pnpm test:watch` 可持續監看）。
- `pnpm test:e2e`：以 Playwright 在 Chromium 執行 `e2e/cadris.spec.ts` 與 `e2e/ingest.spec.ts`（模擬 Tauri IPC）。
- **macOS WebKit Retina 1:1 像素檢查**：
  ```sh
  pnpm exec playwright install webkit
  CADRIS_WEBKIT=1 pnpm exec playwright test --grep "Retina loupe|fits a full-size|fits tall|pans a zoomed photo" --workers=1
  ```

### Rust 檢查與相依稽核

```sh
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
pnpm audit:dependencies
cargo audit --file src-tauri/Cargo.lock --deny yanked
```

> **選配實機 AI 測試環境變數**：設定 `CADRIS_TEST_ONNX_MODELS_DIR`、`CADRIS_TEST_PRO_MODELS_DIR`、`CADRIS_TEST_SEMANTIC_MODELS_DIR` 或 `CADRIS_TEST_FACE_ID_MODELS_DIR` 可加測本機 CoreML／DirectML 端對端推論；設定 `CADRIS_TEST_LIVE_DOWNLOAD=1` 可加測真實 HTTPS 模型下載與 BLAKE3 校驗。

---

## 建置桌面程式

### macOS 原生應用程式

```sh
pnpm tauri build --bundles app
```

輸出：`src-tauri/target/release/bundle/macos/Cadris.app`。

### Windows 原生執行檔

```sh
pnpm tauri build --no-bundle
```

輸出：`src-tauri/target/release/cadris.exe`（需 WebView2 Runtime）。

### CI & Release 自動化管線

[ci.yml](../.github/workflows/ci.yml) 於 `master` push、pull request 與手動觸發時執行單一管線：先檢查版本一致性並偵測遠端標籤，通過前端、契約、Rust、相依稽核與三平台原生建置後，若為新版本（尚未存在對應 `v<version>` 標籤），自動產生結構化 Release Notes（優先讀取 `docs/release-notes/<tag>.md`，否則依 commit 自動分類）、三平台安裝檔、`SHA256SUMS.txt`、簽章更新檔（`.sig` 與 `latest.json`）並建立標籤與 GitHub Release。版本號規範見 [versioning.md](versioning.md)。

---

## 專案結構

```text
src/
├── main.tsx                React 掛載入口
├── App.tsx                 應用程式主殼、雙工作區編排與延遲載入（React.lazy）
├── styles/App.css          版面、八套主題 token 與互動樣式
├── types/                  領域模型、篩選、備份與 IPC 型別（photo.ts、ingest.ts）
├── lib/                    常數、格式化、偏好、圖庫規則、縮圖排程、GPU 診斷、硬體控制與單元測試
├── workers/                背景 Web Worker（diagnostics.worker.ts）
├── hooks/                  偏好、鍵盤、縮放平移、彈窗焦點、AI、語意搜尋、人物聚類、備份與交片 hooks
└── components/
    ├── liquid-glass/       WebGL2 液態玻璃引擎
    ├── common/             共用元件（CachedPhotoImage、ErrorBoundary、Icon）
    ├── dialogs/            延遲載入對話框（CommandPalette、CopyPicksDialog、ProofingPackDialog 等）
    ├── gallery/            虛擬化圖庫與進階篩選
    ├── ingest/             獨立全頁記憶卡備份工作區（IngestWorkspace）
    ├── layout/             標頭、工具列、分類選單、底部列、背景工作與橫幅
    ├── review/             單張檢視、GPU 畫布、直方圖、底片帶、比較與副螢幕
    └── settings/           設定頁面、分區導覽與說明框
src-tauri/
├── src/
│   ├── main.rs             桌面程式入口
│   ├── lib.rs              Tauri Builder、cadris-photo 協定與 80 個 IPC 命令註冊
│   ├── models.rs           跨 IPC 序列化型別
│   ├── commands/           依領域拆分的 Tauri 命令（library、decisions、sessions、tools、ingest）
│   ├── core/               核心模組（db、paths、scan、thumbnails/、raw_engine、ingest/、ai、semantic、faces、makernotes、geo、proofing、protocol、sync、watcher、updater 等）
│   └── tests.rs            Rust 單元與整合測試
├── capabilities/           主視窗與副螢幕 Tauri 權限設定
├── icons/                  Concept 09.1 單色桌面圖示
└── tauri.conf.json         視窗、CSP 安全與打包設定
docs/                       技術架構、產品設計、版本規範、發行說明與驗收文件
e2e/                        Playwright 測試（cadris.spec.ts、ingest.spec.ts、mockTauri.ts）
scripts/                    主題對比檢查與 macOS 封裝簽章驗證
.github/workflows/ci.yml    三平台 CI 與自動發行管線
```

更完整的 IPC 命令清單與資料流架構請見 [architecture.md](architecture.md)。

---

## 技術規格與平台差異

| 格式／能力 | macOS | Windows | Linux（x86_64） |
|---|---|---|---|
| JPEG、PNG、TIFF、WebP、JPEG XL (`.jxl`) | Rust 解碼（含 `jxl-oxide`＋ICC）與本機快取 | 相同 | 相同 |
| HEIC／HEIF、AVIF | 原生 `ImageIO` FFI（`/usr/bin/sips` 退路；AVIF 原圖直讀） | 原生 WIC（AVIF 由 WebView2 直讀） | 依系統／原圖直讀 |
| RAW 預覽與真 RAW 直方圖 | 純 Rust 內嵌預覽 ＋ `ImageIO` ＋ `rawler` 退路與感測器直方圖 | 純 Rust 內嵌預覽 ＋ WIC ＋ `rawler` 完整退路與感測器直方圖 | 純 Rust 內嵌預覽 ＋ `rawler` 完整退路與感測器直方圖 |
| 影片與 Live Photo | 自訂協定 HTTP `206 Range`（4 MiB 分段串流） | 相同 | 相同 |
| 狀態與快取儲存 | 每圖庫 SQLite WAL（Schema v15，含 AI 評分、`f16` 向量、人臉聚類、AF、離線 GPS 與 IPTC） | 相同 | 相同 |
| 原生標籤／中繼資料互通 | 非同步佇列單次 `xattr` 合併寫入 Finder 標籤（不動原檔像素） | 不改原檔 EXIF／`IPropertyStore`，採同目錄 `.xmp` Sidecar | 同目錄 `.xmp` Sidecar |

- **掃描副檔名（不分大小寫）**：`jpg jpeg png heic heif avif jxl tif tiff webp dng raf cr3 cr2 nef arw orf rw2 mp4 mov`。略過以 `.` 開頭的路徑與符號連結。
- **衍生預覽快取**：不透明 RAW／HEIC／TIFF 原尺寸衍生預覽以高品質 JPEG 95＋完整 ICC 快取為 `original-v3`，具實質 Alpha 透明通道時使用 PNG。
- **GPU 診斷**：WebGL2 Fragment Shader 零 CPU 複製計算曝光溢位（`J`）、Sobel 對焦峰值（`P`）、`±2 EV` 曝光模擬、暗部提亮與單通道檢視；不支援 WebGL2 時自動退回 2D Canvas Worker。
- **選配離線 AI 模型（ONNX Runtime，CoreML／DirectML／CPU）**：
  - 核心標準包（~15.8 MB）：NIMA 美學＋UltraFace 人像＋OCEC 閉眼偵測。
  - 專業高階 Pro 包（~176 MB）：CLIP-IQA+ 畫質＋SCRFD-10G 五點眼部定位＋OCEC-L 閉眼偵測。
  - 人物識別聚類（~13 MB）：ArcFace MobileFaceNet（`w600k_mbf.onnx`，Umeyama 對齊＋BLAKE3 校驗）。
  - 多語語意搜尋（~393 MB）：SigLIP 2 Base INT8（768 維 `f16` 向量＋Rayon 平行檢索）。

---

## 資料儲存與備份機制

### 圖庫目錄結構

```text
照片資料夾/
├── DSCF0001.RAF
├── DSCF0001.JPG
└── .cadris/
    ├── manifest.sqlite       旗標、星等、色標、備註、索引、AI 與語意快取、歷程與工作階段（Schema v15）
    ├── manifest.sqlite-wal   SQLite WAL 日誌
    ├── manifest.sqlite-shm   SQLite 共享記憶體檔
    ├── thumbnails/           可重新產生的衍生預覽快取
    └── snapshots/            手動建立的決定快照 JSON
```

- 搬移或備份圖庫時，請先關閉 Cadris，將照片與完整 `.cadris/` 一起複製並保留相對路徑。
- `thumbnails/` 可於設定中安全清除再生；`manifest.sqlite` 保存無法重建的審片紀錄，切勿當作快取刪除。

### Finder 標籤對照（macOS）

| Cadris 狀態 | Finder 標籤 |
|---|---|
| 保留 | `Cadris: Keep`（綠色） |
| 淘汰 | `Cadris: Reject`（紅色） |
| 未審 | 移除上述旗標標籤 |
| 色彩標籤（`6`–`9`） | `Cadris: Red` / `Cadris: Yellow` / `Cadris: Blue` / `Cadris: Purple` |

其他既有 Finder 標籤皆會完整保留。

### 記憶卡雙備份安全原則

- 首次掃描以完整檔案 BLAKE3 雜湊建立計畫，預設回讀驗證比較來源與主／副目的地內容。
- 僅在整批回讀通過、略過項目已核實且未取消時解鎖程式內退卡；快速模式僅核對大小，不授予退卡資格。
- 已取消的批次須重新掃描；退卡成功僅代表裝置安全卸載，清空來源前請先獨立檢查所有必要副本。
- 客戶挑片包像素浮水印支援最多 48 個英文字母、數字、空格及 `- . · / : ©`（不支援中文字形，網頁覆層標題可照常使用中文）。

---

## 完整快捷鍵對照

| 按鍵 | 行為 |
|---|---|
| `Z` / `X` / `U` | 保留／淘汰／清除旗標（保留星等） |
| `1`–`5` / `0` | 設定星等／清除星等（保留旗標） |
| `6`–`9` | 設定色彩標籤（紅／黃／藍／紫；再按清除） |
| `←`／`→`／`↑`／`↓` | 切換相鄰照片、跨列移動，或於放大時平移畫面 |
| `Space` | 圖庫開單張／單張切換整張與 1:1 原始像素／比較切換同步放大 |
| `G` | 回到圖庫檢視 |
| `C` | 加入／移出比較清單（最多 8 張） |
| `F` / `J` / `P` / `A` / `E` | 底片帶／過曝警示／對焦峰值／AF 對焦點／人臉 1:1 巡檢 |
| `Enter` | 展開連拍或視覺相似堆疊 |
| `-`／`=` | 縮小／放大圖庫縮圖 |
| `⌘/Ctrl + 1` / `⌘/Ctrl + 2` | 切換「選片」與「備份」全頁工作區（另保留 `⌘/Ctrl + I` 別名） |
| `⌘/Ctrl + K` | 開啟命令面板 |
| `⌘/Ctrl + R` / `⌘/Ctrl + E` | 在檔案管理員顯示／以外部修圖軟體開啟 |
| `⌘/Ctrl + A` / `⌘/Ctrl + Z` | 全選可見照片／復原上一步（最多 50 步） |
| `Esc` | 清除選取、關閉彈窗或離開設定頁 |

大部分單鍵快捷鍵皆可於「設定 → 快捷鍵」自訂與檢查衝突。

---

## 疑難排解與已知限制

### 常見排解

| 狀況 | 處理方式 |
|---|---|
| 瀏覽器能看到介面但無法選資料夾 | 使用 `pnpm tauri dev` 開啟桌面視窗。 |
| 開發啟動提示 1420 埠被占用 | 關閉先前的開發伺服器或占用 1420 埠的程序。 |
| Playwright 找不到瀏覽器 | 執行 `pnpm exec playwright install chromium webkit`。 |
| 單張預覽失敗 | 依提示檢查檔案與權限後按「重試」，僅重建該張預覽。 |
| 外部重命名後旗標未自動移動 | 至「設定 → 路徑變更」檢視多候選衝突並手動套用。 |
| 獨立 XMP 匯出顯示資料夾已存在 | 選擇尚未包含 `Cadris XMP` 的父資料夾。 |

### 已知限制

- 重新命名自動移轉決定僅涵蓋指紋唯一對應且新路徑無既存決定的情形；跨圖庫搬移與跨裝置自動同步不在設計範圍內。
- 無內嵌預覽的特殊 RAW 檔案需先開啟或建立預覽後才納入 AI 分析；預覽「可用」篩選表示無已記錄失敗，不代表所有照片皆已預先解碼。
- `ort` 目前鎖定 `=2.0.0-rc.15`（待上游發布 `2.0.0` GA 後升級；`ort-sys` 目前僅提供 Apple Silicon `aarch64-apple-darwin` 預編譯檔，無 Intel Mac 預編譯包）。
- Windows 原生 WIC 實機格式驗收、Linux 封裝實機驗收與正式付費 OS 程式碼簽署（Apple Developer ID／Authenticode）狀態詳見 [release-smoke-test.md](release-smoke-test.md)。
