<p align="center">
  <img src="docs/assets/cadris-brand-banner.svg" alt="Cadris — Find the frames worth keeping." width="100%" />
</p>

# Cadris

> Find the frames worth keeping.

Cadris 是以鍵盤為中心的本機照片篩選工具，使用同一套 React／Rust 核心支援 **macOS、Windows 與 Linux（`.AppImage`／`.deb`）**。透過圖庫、單張與多張比較檢視，搭配 Lightroom CC 風格的旗標與星等快捷鍵，快速完成拍攝後的第一輪選片。

篩圖操作不需要匯入照片，也不會移動或刪除原始檔案。決定與星等保存在照片資料夾內；macOS 另外會將保留／淘汰旗標寫入 Finder 標籤。照片檢視與本機分析不需要帳號、API 金鑰或雲端服務。

目前為持續開發中的桌面應用程式。Windows 已具備原生 WIC（Windows Imaging Component）HEIC／RAW 解碼與三平台自動建置管線，惟 Windows 實機格式驗收與正式程式碼簽署／公證仍待上線驗證，詳見下方說明。

[開始使用](#開始使用) · [功能](#功能) · [快捷鍵](#快捷鍵) · [資料與備份](#資料與備份) · [開發](#開發) · [建置桌面程式](#建置桌面程式) · [專案結構](#專案結構) · [疑難排解](#疑難排解)

## 開始使用

已有 `Cadris.app` 或 Windows 執行檔時，可直接開啟程式。若從原始碼開始，請先完成[開發環境設定](#開發)，再執行 `pnpm tauri dev`。

1. 按「開啟照片資料夾」，選擇可讀寫的本機照片資料夾；子資料夾也會一起掃描。
2. 點選照片，使用 `Z` 保留、`X` 淘汰、`U` 清除旗標，或按 `0`–`5` 設定星等。多選時，操作會套用到整個選取範圍。
3. 按 `Space` 開啟單張檢視；程式會先完整呈現構圖，再按 `Space` 或「1:1」以原始像素檢查細節。可用左右鍵換張、滑桿／滾輪縮放與拖曳或方向鍵平移；按 `G` 回到圖庫。
4. 遇到相近畫面時，以 `C` 加入比較清單，再按「比較」同時檢視 2–8 張照片。
5. 使用標頭的「篩選列」按鈕切換「未審／保留／淘汰」篩選，搭配選單列旁的審查進度完成一輪選片。旗標與星等會在每次操作時保存，無須另按存檔。

「設定 → 旗標後自動下一張」可讓旗標快捷鍵操作後接續換張；星等操作不會自動換張。未審篩選中的照片一旦設為保留或淘汰，會從目前清單移除。

## 功能

### 圖庫與篩選

- 遞迴掃描照片，分批回報索引進度，重用未變更檔案的索引資料；略過以 `.` 開頭的檔案／資料夾與符號連結。
- 標頭整合選單列、審查進度、背景工作進度與「篩選列」收合開關（顯示作用中篩選條件數徽章）；展開背景工作可查看掃描、縮圖、AI 分析、語意索引及模型下載的個別進度，按 Esc 收起，完成後自動隱藏。
- 圖庫篩選列預設收合，點選標頭「篩選列」才展開；「進階篩選」以錨定浮動彈窗展開，不壓縮圖庫檢視高度。
- 卡片上方顯示旗標、星等、色標和實際配對格式，下方顯示連拍與 AI 提示。小卡片會精簡資訊，例如「+1」代表另有一個配對檔案。滑鼠停留可查看完整說明。
- 正方形與依照片比例排列的圖庫；正方形格點完整呈現照片，不裁切畫面。可調整縮圖大小，並只渲染可視範圍附近的卡片。
- 搜尋檔名、相機與鏡頭；依檔名、拍攝時間或星等排序。
- 依旗標、最低星等、相機、鏡頭、**離線 GPS 拍攝地點（國家／城市）與「僅含 GPS」**、日期、焦段、ISO、光圈、檔案大小、連拍、RAW／Live Photo 配對與預覽失敗紀錄篩選。
- 內建待審、保留、淘汰、連拍、RAW 配對、已評等與需要人工確認等智慧集合；這些是篩選預設，不會搬動檔案。
- 支援單張選取、範圍選取、加選與批次設定旗標／星等。

### 單張、比較與連拍

- 單張檢視完整保留無遮擋畫面，初次開啟呈現完整構圖；底部評等欄旁整合「1:1」原始像素檢查與縮放控制，「輔助」彈出選單整合 **WebGL2 GPU 著色器即時診斷**（零 CPU `getImageData` 複製，全解析度計算曝光溢位 `J` 與 Sobel 對焦峰值 `P`，不支援 WebGL2 時自動退回 2D Canvas Worker）、側欄「曝光／通道檢視」提供非破壞暫時 `±2 EV` 曝光模擬、暗部提亮 (`+1`–`+3`) 與 `R / G / B / 灰階` 單通道檢視（可選切圖自動歸零，絕不寫入原檔或 XMP），以及相機主動 AF 對焦點疊層（`A`，純 Rust 解析 Sony／Canon／Nikon／Fujifilm MakerNotes 與標準 EXIF SubjectArea 並自動校正 EXIF 旋轉）、底部底片帶（`F`）與 **按需「真 RAW 感測器直方圖」切換**（`預覽 JPG`／`真 RAW`，直接以 `rawler` 讀取原始感測器位元深度與 R/G/B 通道溢位比例）。缺少的拍攝時間、相機、鏡頭或曝光資料會顯示為 `—`。
- 最多 8 張同步比較，支援「同臉並排」一鍵鎖定比較照片中同一位人物（優先 VIP）的臉部裁切並列對比，並可同步縮放、拖曳或方向鍵平移，以及切換中央或四角檢查區域。
- 同一資料夾內，同主檔名的 RAW 與 JPEG／HEIC 等已算圖格式會合併為配對項目；同目錄同主檔名的 Apple Live Photo（`HEIC`/`JPG` + `MOV`）亦自動合併並於單張檢視提供 **`LIVE`** 動態播映鈕；亦支援混合拍攝的輕量短片（`.mp4`/`.mov`，透過 HTTP `206 Range` 4 MiB 分段串流播映與旗標／複製精選）。配對操作會一起更新其旗標與星等。
- 依拍攝時間將同一資料夾內至少 3 張相鄰照片歸為連拍組（預設間隔 1.5 秒，可於設定調整為 0.5–5 秒），並可透過圖庫堆疊切換「不折疊／時間連拍／視覺場景」以即時相似度滑桿（75%–95%）收合相似畫面（未建語意索引時自動退回本機 pHash），亦可從命令面板執行「找相似照片」以圖找圖、加入比較並手動指定最佳照片。

單張檢視的縮放百分比表示目前顯示像素相對於預覽來源像素的比例；在 macOS 上，按「1:1」會依目前螢幕的像素密度，將一個預覽像素對應到一個顯示像素。Retina 螢幕上相同照片占用的視窗面積可能比舊版小。比較檢視的「放大預覽 1.8×」會同步放大各張衍生預覽。若需檢查 1:1 像素，請切換至單張檢視。

### 審片紀錄與本機工具

- 支援最多 50 步的旗標與星等復原堆疊（`⌘Z`／`Ctrl+Z`）；單張檢視另提供已保存的決策歷程與單筆還原入口。
- 設定頁可保存／暫停／繼續工作階段、建立決定快照，以及將快照中較舊的旗標與星等安全合併回仍存在的照片。
- 監看外部新增、刪除、重新命名或改寫照片（內建寫入穩定性檢查，防止連線拍攝大檔寫到一半顯示破圖），預設顯示重新整理提示由使用者決定何時重掃；另於圖庫工具列與命令面板提供 **「棚拍即時追隨（Live Ingest）」** 開關，開啟後新照片寫入完成即無閃爍背景增量更新、自動跳至最新畫面並即時同步至第二螢幕（手動切換檢視舊照時自動暫停追隨並顯示「回到最新」按鈕）。此外內建 **多卡讀取雙備份匯入（`⌘I`／`Ctrl+I`）**，掃描時計算檔案完整 BLAKE3，複製時再次確認來源並同步寫入主／副目的地，預設回讀驗證、支援多機時差校準、RAW+JPG 同號配對、雙卡槽去重與 MHL／Markdown 交接報告匯出。外部重命名若出現多個相同檔案指紋的候選，會在「設定 → 路徑變更」交由使用者手動決定套用、保留舊記錄或捨棄。
- 速度優先、平衡、品質優先三種預覽模式；可調整預載數量、快取容量上限（預設 2 GB）與清除縮圖快取，並顯示快取佔用與磁碟可用空間。
- 本機 AI 影像評估（ONNX Runtime，macOS 支援 CoreML、Windows 支援 DirectML）：內建多尺度局部銳利度（保護淺景深散景）、曝光與相似畫面分組，支援 Producer-Consumer 動態批次推論（Batch 8）與「AI 品質＋SigLIP 2 語意單次解碼合併管線」，並可在「設定 → 本機 AI 模型與品質分析」一鍵下載核心離線模型（NIMA 美學品質 ~12.9 MB + UltraFace 人像對焦 ~1.3 MB + OCEC 閉眼偵測 ~1.7 MB，合計 ~15.8 MB）或切換為「專業高階 Pro」模型包（CLIP-IQA+ 畫質 ~153 MB + SCRFD-10G 人臉與五點眼部定位 ~16.9 MB + OCEC-L 閉眼偵測 ~6.4 MB，合計 ~176 MB，標準與 Pro 可各自下載、刪除與自由切換，Pro 於單張檢視按 `E` 會直接放大到最清晰的眼睛），另可於設定選配「開啟圖庫時自動於背景執行 AI 分析與語意索引」（預設關閉）。提供疑似模糊／閉眼標記、人臉 1:1 巡檢（`E` 鍵）與「依 AI 建議套用」預覽彈窗（支援「每組相似場景保留最佳 1 張」與「目標保留張數 Magic Number」，並可單步 `⌘Z` 復原）。
- 本機人物識別聚類與 VIP 主角權重（選配獨立下載 **ArcFace MobileFaceNet `w600k_mbf.onnx`**，約 13 MB，BLAKE3 校驗）：Standard 透過臉框裁切即可運作，Pro 自動升級為 SCRFD-10G 5 點 Umeyama 仿射對齊；人臉 `f16` 向量獨立保存於每圖庫 SQLite（Schema v15），可透過「人物與 VIP 主角」視窗改名、合併重複人物、點選篩選，標記 **VIP ★** 後 AI 閉眼／模糊評估自動聚焦主角並忽略背景路人、`E` 鍵優先跳臉、`Compare` 支援同臉並排，且批次套用優先保留清晰 VIP 畫面。
- 離線多語語意搜尋、視覺場景分群與零樣本自動標籤（選配獨立下載，Apache 2.0 授權 **SigLIP 2 Base INT8**，合計 ~393 MB）：於設定頁下載並將 768 維向量以精簡 `f16` 格式快取於圖庫 SQLite（Schema v15）搭配 Rust 記憶體快取與 Rayon 平行檢索。支援離線以繁簡中文、日文或英文自然語言描述搜尋畫面內容、**「視覺相似場景堆疊」即時相似度滑桿（75%–95%）**、**「找相似照片（Find Similar）」**，以及依自訂詞表預覽套用的離線自動標籤。
- 廣色域色彩管理（ICC / EXIF）：掃描時自動識別內嵌 ICC Profile（Display P3、Adobe RGB、ProPhoto RGB、Rec. 2020、sRGB）並於單張資訊顯示；生成 JPEG / PNG 縮圖與 RAW 內嵌預覽時完整保留原檔 ICC Profile，確保廣色域螢幕精準呈現色調。
- 雙螢幕審片模式與審片統計報告：從「檢視」開啟獨立雙螢幕預覽視窗（自動定位至第二顯示器、即時同步選取照片／主題／旗標與 1:1 切換）。「交付」選單與命令面板提供「審片統計與交片報告」，按機身、鏡頭、焦段、光圈、ISO、色彩空間、拍攝日期與 AI 品質分佈產出圖表，並支援一鍵複製或匯出 Markdown／JSON 交片報告。
- 後期軟體串接、IPTC 編目、離線客戶挑片包與硬體控制器：提供非破壞「複製精選檔至資料夾」、**「匯出離線客戶挑片包（浮水印 HTML）」**（零帳號、100% 離線壓印像素浮水印並輸出單檔 HTML 或資料夾套件，客戶於瀏覽器精選／評等／留言後匯出 JSON 即可透過「匯入外部決定」直接回匯 Cadris）、原地標準 `.xmp` Sidecar 安全合併（寫入旗標、星等、色標、備註、`dc:subject`／`lr:hierarchicalSubject` 階層關鍵字與 `dc:creator`／`dc:rights`／`photoshop:City`／`Country` IPTC 欄位，可選自動併入已命名人物名稱並完整保留 Lightroom／Capture One 調色參數）、Photo Mechanic 風格 **Code Replacement**（匯入 Tab 分隔 `.txt`，於備註與關鍵字輸入 `\代碼\` 即時展開）、外部決定匯入（`.xmp`／Finder／JSON）、色彩標籤（`6`–`9`）、Finder／外部修圖軟體直開（`⌘R`／`⌘E`），以及實體硬體控制器支援（Web Gamepad API 支援 8BitDo Micro／Joy-Con／Xbox／DualSense 與搖桿 1:1 平移；Rust `midir` 原生支援 macOS CoreMIDI 與 Windows WinMM 旋鈕／按鍵盤互動錄製映射）。內建 `tauri-plugin-updater` 條件式簽章應用程式內更新（設定簽章金鑰時啟用一鍵安裝，未設定時自動降級至 GitHub Releases 下載檢查）。
- 頂端工具列將指令分為「圖庫」、「檢視」、「篩選」、「AI 工具」（含「AI 最佳加入比較」）、「交付」與「外觀」。展開選單後用左右鍵換類別、上下鍵選指令、Enter 執行、Esc 收合。設定頁左側可切換區段，窄視窗改用頂端選單。點選區段標題旁的資訊按鈕可閱讀詳細說明。
- 品牌識別採用 Cadris 09.1 純粹單線單色系統（Pure Single-Line Monochrome，支援光學線寬補償與 macOS 觀景窗角標／Windows 深色方形圖示），零色彩干擾攝影校色；介面提供午夜藍、石墨、暖灰、深海、梅影、琥珀、銀墨與純黑八套主題，命令面板（`⌘K`／`Ctrl+K`），單張底部底片帶（`F`），即時 RGB 直方圖／過曝警示（`J`）／對焦峰值（`P`），以及可自訂、檢查衝突與還原預設值的快捷鍵。

## 支援格式與平台差異

| 格式／能力 | macOS | Windows |
|---|---|---|
| JPEG、PNG、TIFF、WebP、JPEG XL (`.jxl`) 預覽 | Rust 影像解碼（含純 Rust `jxl-oxide`＋ICC）與本機快取 | 相同 Rust 解碼流程 |
| HEIC／HEIF、AVIF 預覽 | 原生 macOS `ImageIO` FFI 硬體解碼（`/usr/bin/sips` 為退路；AVIF 原圖直讀） | 原生 Windows WIC（需系統對應延伸模組；AVIF 原圖由 WebView2 原生直讀） |
| RAW 預覽與真 RAW 直方圖 | 純 Rust 內嵌預覽 ＋ 原生 `ImageIO` ＋ 純 Rust `rawler` 解碼退路與按需感測器直方圖 | 純 Rust 內嵌預覽 ＋ 原生 Windows WIC ＋ 純 Rust `rawler` 完整解碼退路（無須 Raw Image Extension 亦可檢視）與按需感測器直方圖 |
| 旗標、星等、色標與 AI 快取 | 圖庫內的 SQLite（Schema v15，含 AI 評分、`f16` SigLIP 2 語意向量、人臉聚類與 VIP、AF／MakerNotes、離線 GPS 地點與 IPTC 關鍵字） | 相同 SQLite 資料格式 |
| 原生檔案標籤／中繼資料互通 | 非同步佇列單次合併寫入 Finder 旗標與色彩標籤（`xattr` 不動原檔像素） | 不寫入原檔 EXIF／`IPropertyStore`（嚴守非破壞原則），改採標準同目錄 `.xmp` Sidecar 互通 |

掃描接受的副檔名（不分大小寫）：

```text
jpg jpeg png heic heif avif jxl tif tiff webp
dng raf cr3 cr2 nef arw orf rw2
mp4 mov
```

「可掃描」不代表「一定能顯示預覽」。單張檢視會優先取得完整尺寸預覽：JPEG、PNG、WebP、AVIF 直接讀取原始影像；`.mp4`/`.mov` 透過自訂協定 HTTP `206 Range` 串流播映；TIFF、HEIC／HEIF、JXL 與 RAW 則依平台與純 Rust 引擎解碼出最高可用解析度的衍生預覽（不透明影像以高品質 JPEG 95＋完整 ICC 快取為 `original-v3`，僅具實質 Alpha 透明通道時使用 PNG，大幅加快 1:1 開圖速度並減少磁碟佔用）。RAW／Live Photo 配對通常以靜態已算圖檔案作為主要畫面。

Linux（`x86_64`）自 `v1.0.0` 起已納入正式桌面交付平台，由統一 CI 產出 `.AppImage` 與 `.deb` 安裝包。

## 快捷鍵

| 按鍵 | 行為 |
|---|---|
| `Z` | 保留 |
| `X` | 淘汰 |
| `U` | 清除旗標，回到未審；保留星等 |
| `1`–`5` | 設定星等 |
| `0` | 清除星等；保留旗標 |
| `6`–`9` | 設定色彩標籤（紅／黃／藍／紫；再按一次清除） |
| `←`／`→` | 依目前篩選與排序切換上一張／下一張 |
| `↑`／`↓`（圖庫） | 在圖庫格點中上下跨列移動 |
| `↑`／`↓`／`←`／`→`（放大焦點在畫面時） | 在已放大的單張或比較畫面中平移檢視區域 |
| `G` | 回到圖庫檢視 |
| `C` | 將目前照片加入／移出比較清單 |
| `Space`（圖庫） | 開啟目前照片的單張檢視 |
| `Space`（單張） | 在整張構圖與目前預覽來源的原始像素 1:1 檢視之間切換 |
| `Space`（比較） | 切換同步細節縮放 |
| `F` | 切換單張檢視底部底片帶 |
| `J` | 切換過曝／死黑曝光溢位警示（單張檢視） |
| `P` | 切換對焦峰值疊層（單張檢視） |
| `A` | 切換相機主動 AF 對焦點疊層（單張檢視） |
| `E` | 人臉 1:1 自動巡檢（VIP 主角優先，多人連按依序跳臉） |
| `Enter` | 展開目前折疊的連拍或視覺相似堆疊 |
| `-`／`=`（圖庫） | 縮小／放大縮圖 |
| `⌘K`／`Ctrl+K` | 開啟液態玻璃命令面板（搜尋所有操作、篩選、主題與最近圖庫） |
| `⌘R`／`Ctrl+R` | 在 Finder／檔案總管顯示目前照片 |
| `⌘E`／`Ctrl+E` | 以外部修圖軟體開啟目前照片 |
| `⌘A`／`Ctrl+A` | 全選目前可見照片 |
| `Esc` | 清除目前選取或「找相似照片」篩選橫幅；開啟彈窗、星等選單或設定頁時則關閉／取消 |
| `⌘Z`／`Ctrl+Z` | 復原上一步旗標、星等或色彩標籤操作（最多 50 步，含批次操作） |

點選照片可選取單張，`Shift` + 點選可選取範圍，`⌘`／`Ctrl` + 點選可加選或取消選取；搭配 `Shift` 可將範圍加入既有選取。雙擊照片可開啟單張檢視。

除了固定的 `Esc`、方向鍵跨列／平移與復原組合鍵，其餘表列操作可在「設定 → 快捷鍵」改為未使用的單一按鍵。自訂快捷鍵保存在這台電腦的應用程式設定中。輸入搜尋文字、操作表單欄位或焦點位於按鈕／展開區塊上時，不會誤觸篩圖快捷鍵。

## 資料與備份

**記憶卡備份**　按 Ctrl/⌘ + 2 開啟備份，Ctrl/⌘ + 1 回到選片。首次掃描會完整讀取每個候選檔案，大容量卡片與影片可能需要較久。請保持來源與目的地連接。兩個資料夾可能位於同一顆硬碟，重要工作請使用獨立裝置。

- 預設回讀模式會比較來源與目的地內容。僅在整批回讀通過、略過項目已核實且未取消時提供程式內退卡。快速模式只確認目的地大小，不授予退卡資格。
- 已取消的批次請重新掃描。未取消的失敗批次可補傳，若來源已變更請重新規劃。預覽後新增的同名目標會保留。帳本或紀錄保存失敗會顯示警告。
- 匯出報表請選擇新的 .mhl 或 .md 檔名。退卡不代表適合清空來源，請先獨立檢查所有必要副本。
- 客戶挑片包的像素浮水印支援最多 48 個英文字母、數字、空格及 `- . · / : ©`，英文字母以大寫壓印。中文標題可照常使用。

每個選取的照片資料夾都是獨立圖庫。第一次開啟時，Cadris 會在該資料夾建立 `.cadris`：

```text
照片資料夾/
├── DSCF0001.RAF
├── DSCF0001.JPG
└── .cadris/
    ├── manifest.sqlite       旗標、星等、色標、備註、索引、AI 分析快取、歷程與工作階段
    ├── manifest.sqlite-wal   SQLite 運作時可能出現的日誌
    ├── manifest.sqlite-shm   SQLite 運作時可能出現的共享記憶體檔案
    ├── thumbnails/           可重新產生的衍生預覽
    └── snapshots/            手動建立的決定快照 JSON
```

`manifest.sqlite`（目前 Schema v15）是篩圖決定的主要資料來源，使用相對路徑對應照片，同時持久化色彩空間、AI 分析結果（`ai_assistance_cache`）與選配離線 `f16` 語意向量（`ai_semantic_embeddings`），讓重開圖庫秒級還原評分、人臉框、多語搜尋與視覺場景聚類。Finder 標籤與 `.xmp` sidecar 為外部相容同步呈現；如需從既有工作帶回決定，可在「設定 → 匯入既有決定」手動選擇從 `.xmp`、Finder 標籤或 JSON 安全匯入（預設僅補齊未審照片）。

備份或搬移圖庫時，先關閉 Cadris，再把照片與完整的 `.cadris` 資料夾一起複製，保留內部相對路徑。不要只複製仍在使用中的 `manifest.sqlite` 而漏掉其日誌。快捷鍵、主題與部分預覽偏好存於應用程式的本機設定，不會隨圖庫搬移。

`thumbnails/` 只包含衍生預覽，可透過「設定 → 縮圖快取 → 清除縮圖快取」重新建立；`manifest.sqlite` 則包含無法由照片重建的選片紀錄，不應當作快取刪除。

決定快照保留建立當時已有的旗標與星等。介面的「合併快照」只會補回早於該快照建立時間的決定，不會覆寫快照建立之後的新變更；但仍不是跨裝置衝突合併，且快照不包含完整圖庫資料，不能取代整份 `.cadris` 備份。

照片檢視、索引、預覽與技術提示均在本機執行。安裝開發相依套件及執行套件稽核需要網路；應用程式內沒有照片上傳流程。

## Finder 標籤同步

macOS 設定旗標或色彩標籤時，會透過 `native_sync_queue` 非同步佇列在單次 `xattr` 讀寫中合併更新對應照片的 Finder 延伸屬性；星等與備註保存在 Cadris 資料庫與 XMP 中。

| Cadris 狀態 | Finder 標籤 |
|---|---|
| 保留 | `Cadris: Keep`（綠色） |
| 淘汰 | `Cadris: Reject`（紅色） |
| 未審 | 移除上述旗標標籤 |
| 色彩標籤（`6`–`9`） | `Cadris: Red` / `Cadris: Yellow` / `Cadris: Blue` / `Cadris: Purple` |

Cadris 只管理上述完整標籤名稱，其他既有 Finder 標籤會完整保留。同步失敗時，決定仍先保存在 SQLite，待同步項目會留在佇列，可從「設定 → 同步」查看問題、重試等待中的同步，或重新同步所有照片。

Windows 不使用 `IPropertyStore` 直接改寫照片原檔內的 EXIF／IPTC 位元組，以嚴守 Cadris 的非破壞式承諾；跨軟體旗標、星等與色標互通請使用原地 `.xmp` Sidecar 合併功能。

## 匯出、交片與外部決定匯入

開啟圖庫後，可從「交付」選單、設定頁或命令面板（`⌘K`／`Ctrl+K`）使用以下非破壞式交付工具：

| 功能／格式 | 輸出與行為說明 |
|---|---|
| **複製精選檔（Copy Picks）** | 依「保留／3 星以上／目前篩選」非破壞複製至指定資料夾；支援 RAW+JPEG 成對／僅 RAW／僅已算圖、可選保留子目錄結構；目標已有相同檔安全略過，不同檔自動加 `_2`/`_3` 尾碼避免覆蓋 |
| **原地 `.xmp` Sidecar 合併** | 使用 `quick-xml` 標準 XML 解析器安全合併寫入同目錄 `.xmp`（更新 `xmp:Rating`、`xmp:Label`、`dc:description`），完整保留既有 Adobe Camera Raw／Lightroom／Capture One 調色參數與關鍵字；提供手動一鍵寫入與選配自動同步開關（預設關閉） |
| **CSV 匯出** | 每個索引檔案的相對路徑、檔名、格式、相機、鏡頭、拍攝時間、旗標、星等、色彩標籤與備註（自動中和試算表公式注入） |
| **JSON 匯出** | 帶有 `schema: 2` 與 `decisions` 的結構化決定清單 |
| **獨立 XMP 匯出** | 在所選父資料夾下建立全新 `Cadris XMP/`，保留子目錄結構輸出 sidecar 檔案 |
| **外部決定匯入** | 支援從同目錄 `.xmp`、macOS Finder 標籤或 Cadris JSON 匯入旗標、星等、色標與備註（預設僅補齊未審照片，不覆蓋已審項目） |

限制說明：
- 獨立 XMP 匯出應選擇尚未包含 `Cadris XMP` 的父資料夾；若目標資料夾已存在會拒絕覆寫。
- 同一路徑主檔名的 RAW + JPEG 會合併寫入單一 `.xmp` 檔（優先保留已審核或較高星等的決定）。

## 開發

### 環境需求

- Git 與此 repository 的存取權限。
- Node.js 22.x 的最新修補版本，或較新的相容版本；目前 CI 使用 Node.js 22。請使用符合 pnpm 與鎖定相依套件需求的版本。
- pnpm 11.x，與目前 CI 一致。安裝方式可參考 [pnpm 官方文件](https://pnpm.io/installation)。
- Rust stable 與 Cargo；執行品質檢查另需 `rustfmt` 與 `clippy`。
- macOS：Xcode Command Line Tools。
- Windows：Microsoft C++ Build Tools 的「使用 C++ 的桌面開發」工作負載、Windows SDK、Microsoft Edge WebView2 Runtime，以及 Rust MSVC 工具鏈。

平台套件安裝與 Rust 設定請參考 [Tauri 官方環境需求](https://v2.tauri.app/start/prerequisites/)。Rust 端使用隨套件編譯的 SQLite，不需要另外架設資料庫服務。

### 取得與啟動

```sh
git clone https://github.com/AllenXiao1230/Cadris.git
cd Cadris
pnpm install --frozen-lockfile
pnpm tauri dev
```

第一次啟動會編譯 Rust 相依套件，通常比後續啟動久。Tauri 會自動啟動前端開發伺服器並開啟桌面視窗；不需要另外執行 `pnpm dev`。

若只需調整前端，可以執行：

```sh
pnpm dev
```

前端網址為 `http://127.0.0.1:1420`。一般瀏覽器沒有 Tauri 的資料夾對話框、照片讀取或 SQLite 功能；完整選片流程請使用 `pnpm tauri dev`。

### 驗證

前端檢查與瀏覽器流程測試：

```sh
pnpm test:contrast
pnpm build
pnpm test
pnpm exec playwright install chromium
pnpm test:e2e
```

`pnpm test` 透過 Vitest 執行核心邏輯（Node 環境）與關鍵元件（jsdom 環境）單元測試。含 React 整合、鍵盤工作流、單張診斷、AI 批次套用、交付對話框與 Tauri 事件的操作流程由 `pnpm test:e2e` 在 Chromium 執行；另可用 `CADRIS_WEBKIT=1 pnpm exec playwright test --grep "Retina loupe|fits a full-size|fits tall|pans a zoomed photo" --workers=1` 在 WebKit 驗證 Retina 1:1 像素清晰度（需先 `pnpm exec playwright install webkit`）。Playwright 第一次執行前需安裝 Chromium；Linux CI 使用 `pnpm exec playwright install --with-deps chromium` 補齊系統相依套件。測試會自動啟動開發伺服器。`pnpm test:watch` 可在修改核心邏輯時持續執行單元測試。

Rust 檢查與套件稽核：

```sh
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
pnpm audit:dependencies
```

> 選配實機測試環境變數：設定 `CADRIS_TEST_ONNX_MODELS_DIR=<標準模型目錄>`、`CADRIS_TEST_PRO_MODELS_DIR=<Pro 模型目錄>`、`CADRIS_TEST_SEMANTIC_MODELS_DIR=<SigLIP 2 模型目錄>` 或 `CADRIS_TEST_FACE_ID_MODELS_DIR=<Face ID 模型目錄>` 可加測本機 CoreML／DirectML 端對端推論與合併管線；設定 `CADRIS_TEST_LIVE_DOWNLOAD=1` 可加測真實 HTTPS 模型下載與 BLAKE3 驗證。

[CI & Release 統一工作流程](.github/workflows/ci.yml) 於 `master` 分支 push、pull request 與手動觸發時執行單一管線（透過 `concurrency` 避免 PR 重複排隊，且不再監聽獨立 tag push 事件，確保每次推送只觸發一次 Actions）：先驗證 `package.json`、`tauri.conf.json` 與 `Cargo.toml` 版本一致並偵測遠端是否已存在對應 `v<version>` 標籤，再通過前端、Rust、相依套件稽核，以及 Windows 原生建置、macOS WebKit Retina 1:1 像素檢查與簽章驗證；若 `master` 推送包含尚未發布的新版本號（或手動勾選強制發行），同一條管線會直接產出 macOS（`.dmg`、`.app.tar.gz`）與 Windows（`.msi`、NSIS `.exe`）安裝包、`SHA256SUMS.txt` 並自動建立標籤與公開 GitHub Release（支援選配 Apple／Tauri 簽署與公證 secrets，未設定 Apple 憑證時，macOS 僅產出臨時簽署的測試包）。最新執行結果可查看 [GitHub Actions](https://github.com/AllenXiao1230/Cadris/actions)。

Playwright 流程使用模擬的 Tauri 回應，不能取代真實桌面環境的照片預覽、Finder 標籤與格式相容性測試。原生驗證應使用測試用照片副本，確認開啟、預覽、批次決定、重新開啟後保留資料，以及平台標籤同步。每個候選版依照[發行前實機驗收清單](docs/release-smoke-test.md)記錄 JPEG、HEIC、RAW 與封裝程式的結果。

## 建置桌面程式

請在對應作業系統完成開發環境安裝後建置。以下指令會自動先執行前端建置；輸出位置以未指定額外 target 或 Cargo 輸出目錄為準。

### macOS 原生應用程式

```sh
pnpm tauri build --bundles app
```

輸出：`src-tauri/target/release/bundle/macos/Cadris.app`。

此指令只產生 `.app`，不產生 `.dmg`。建置完成後可直接開啟，或將 `.app` 複製至「應用程式」。

### Windows 原生執行檔

```sh
pnpm tauri build --no-bundle
```

輸出：`src-tauri/target/release/cadris.exe`。執行電腦需要 WebView2 Runtime；此指令不產生安裝程式。

macOS 工作流程在封裝後及掛載 DMG 後各驗證一次 App 簽章。臨時簽章（ad hoc）只供測試，無法取代 Developer ID 與 Apple 公證。正式發行前請依[發行驗收清單](docs/release-smoke-test.md)設定憑證，並以瀏覽器下載的檔案實測首次開啟。

## 專案結構

```text
src/
├── main.tsx                React 掛載入口
├── App.tsx                 應用程式主殼、圖庫狀態與延遲載入（React.lazy）編排
├── styles/App.css          版面、八套主題 token 與互動樣式
├── types/photo.ts          領域模型、篩選與 IPC 型別
├── lib/                    常數、格式化、偏好讀寫、圖庫規則、縮圖排程、單張像素量測、預覽錯誤分類、影像診斷與單元測試
├── workers/                背景 Web Worker（diagnostics.worker.ts 計算直方圖／溢位／對焦峰值）
├── hooks/                  偏好、鍵盤、縮放平移、彈窗焦點、AI 輔助、語意搜尋、審片動作、交片工具與命令面板 hooks
└── components/
    ├── liquid-glass/       WebGL2 液態玻璃引擎（engine、dom-snapshot、GlassLayer、GlassLens）
    ├── common/             共用元件（CachedPhotoImage、ErrorBoundary、Icon）
    ├── dialogs/            彈窗與對話框（CommandPalette、AnalyticsReportDialog、CopyPicksDialog、AiBatchApplyDialog，延遲載入 chunk）
    ├── layout/             標頭、工具列、分類選單、底部列、空白態、背景工作與續接／完成橫幅
    ├── gallery/            虛擬化圖庫與進階篩選
    ├── review/             單張檢視、直方圖、底片帶、多張比較與雙螢幕預覽視窗
    └── settings/           設定頁面、分區導覽與說明框（延遲載入 chunk）
src-tauri/
├── src/
│   ├── main.rs             桌面程式入口
│   ├── lib.rs              Tauri Builder、cadris-photo 協定註冊與命令總匯
│   ├── models.rs           跨 IPC 序列化型別
│   ├── commands/           依領域拆分的 Tauri 命令層（library、decisions、sessions、tools）
│   ├── core/               核心模組（db、paths、scan、thumbnails/、image_budget、protocol、sync、watcher、ai、assistance、color、copy_picks、export、secondary、semantic、updater）
│   └── tests.rs            Rust 單元與整合測試
├── capabilities/           Tauri 權限設定
├── icons/                  macOS（觀景窗角標）／Windows（深色方形）Concept 09.1 單色桌面圖示
└── tauri.conf.json         視窗、安全與打包設定
docs/
├── product.md              產品定位、選片工作流與互動原則
├── architecture.md         前後端分層、IPC 命令表與快取／資料流架構說明
├── task-log.md             專案任務完成紀錄
├── release-smoke-test.md   發行前實機驗收清單
├── performance-ui-review.md 選片效能與介面檢查紀錄
└── assets/
    └── cadris-brand-banner.svg  Concept 09.1 單色橫式標語橫幅
public/                     靜態資源（Concept 09.1 介面標誌 `cadris-logo.svg` 與光學補償 `favicon.svg`）
e2e/                        Playwright 瀏覽器流程測試（Chromium 與 WebKit Retina）
scripts/                    主題對比檢查與 macOS 封裝簽章驗證（check-theme-contrast.mjs、verify-macos-bundle.sh）
.github/workflows/          CI 品質檢查與三平台自動發行統一管線（ci.yml）
```

前端透過 Tauri 命令與 Rust 核心互動，影像經由本機 `cadris-photo` 自訂協定提供給介面。更完整的分層與 IPC 命令清單請見 [docs/architecture.md](docs/architecture.md)；產品定位與互動原則見 [docs/product.md](docs/product.md)。

## 疑難排解

| 狀況 | 處理方式 |
|---|---|
| 瀏覽器能看到介面，但無法選擇照片資料夾 | 使用 `pnpm tauri dev` 開啟桌面視窗。 |
| 圖庫無法開啟或決定無法保存 | 確認資料夾與照片仍存在，且圖庫可讀寫，允許建立 `.cadris`。 |
| 照片沒有出現在圖庫 | 檢查副檔名；以 `.` 開頭的路徑與符號連結會被略過。 |
| 單張照片預覽失敗 | 依提示檢查檔案位置、權限、磁碟空間或格式支援，按「重試」只重新取得該張預覽。無須清除全部快取。 |
| 僅使用快取時缺少完整尺寸預覽 | 按「建立此張預覽」即可產生這一張的快取，其他照片仍沿用原本的設定。 |
| 預覽停留在舊內容 | 先處理外部更新的重新整理提示；仍有問題時執行「設定 → 縮圖快取 → 清除縮圖快取」，再重新開啟圖庫。 |
| 已設旗標但 Finder 標籤未變更 | 查看「設定 → 同步」，確認檔案允許寫入延伸屬性後重試；SQLite 內的決定與同步狀態分開保存。 |
| 外部重命名後旗標未自動跟著移動 | 開啟「設定 → 路徑變更」，檢查是否有多個相同指紋的候選並手動套用或處理。 |
| 搬移圖庫後旗標或星等消失 | 確認一併搬移原有 `.cadris`，保留相對路徑，並開啟相同層級的圖庫根目錄。 |
| 開發啟動提示 1420 埠被占用 | 關閉先前的開發伺服器或占用該埠的程序，再啟動；此專案固定使用 1420。 |
| Playwright 找不到瀏覽器 | 先執行 `pnpm exec playwright install chromium`。 |
| XMP 匯出顯示資料夾已存在 | 選擇另一個尚未包含 `Cadris XMP` 的父資料夾。 |

## 已知限制

- 重新命名後自動保留決定只涵蓋指紋能唯一對應、且新路徑沒有既存決定的情況；若出現多個候選則需至「設定 → 路徑變更」手動處理。跨圖庫搬移與跨裝置衝突仍需另外處理。
- 本機 AI 品質分析結果僅供人工輔助參考，不會未經確認自動淘汰或修改旗標（可透過「依 AI 建議套用」預覽彈窗手動確認批次套用並單步復原）；對於尚未產生預覽快取或無內嵌 JPEG 預覽的特殊 RAW 檔案，需先開啟或建立預覽後才能納入分析。
- 預覽「可用」篩選目前表示沒有已記錄的失敗，不代表每張照片都已成功預先解碼。
- Windows 端原生 WIC 解碼已通過 GitHub Actions `windows-latest` 編譯與單元測試，惟仍待 Windows 實體機以真實 HEIC／RAW 照片完成 [發行前實機驗收清單](docs/release-smoke-test.md) 並視需求配置 Apple Developer ID／Authenticode 簽署憑證；`ort` 待上游發布 `2.0.0` GA 後再由 `2.0.0-rc.15` 升級（註：`ort-sys 2.0.0-rc.15` 僅提供 Apple Silicon `aarch64-apple-darwin` 預編譯二進位檔，無 Intel Mac 預編譯包）；跨裝置自動同步與自動刪除／改寫原始照片不在產品設計範圍內。

## 版本號規範（SemVer）

Cadris 採用 `MAJOR.MINOR.PATCH`（例如 `1.3.0`）語意化版本：

- **`MAJOR`（主版本，例 `2.0.0`）**：破壞性變更——不向下相容的 `.cadris/manifest.sqlite` 結構或資料遷移、移除核心功能、重大工作流程改版，或最低作業系統支援調升。
- **`MINOR`（次版本，例 `1.3.0`）**：向下相容的新功能或顯著體驗升級——新工作區／工具、新格式或 AI 模型支援、CI／自動更新能力擴充、可觀察的介面與無障礙強化。
- **`PATCH`（修補版本，例 `1.3.1`）**：向下相容的錯誤修正與維護——Bug 修復、備份／安全性修補、效能調校、相依漏洞更新與文件修正。

回報問題時，請附上 Cadris 版本、作業系統、影像格式／相機型號、重現步驟與相關錯誤訊息。涉及照片預覽時，可使用可分享的測試照片說明；問題追蹤入口為 [GitHub Issues](https://github.com/AllenXiao1230/Cadris/issues)。
