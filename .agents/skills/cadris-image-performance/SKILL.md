---
name: cadris-image-performance
description: 量測與診斷 Cadris 大型圖庫、RAW 解碼、縮圖冷快取、單張換圖、GPU、AI 及副螢幕的延遲或記憶體回歸。
---

# Cadris 影像效能

先選使用者遇到的操作和可見結果，例如開資料夾到第一屏可辨識縮圖，或按方向鍵到正確照片的原尺寸預覽呈現。記錄提交、平台、CPU/GPU、RAM、儲存裝置、建置模式、格式與像素分布、DPI、視窗尺寸、預載、AI 與副螢幕開關。沿用 `docs/performance-ui-review.md` 的場景，歷史數字只當參考。

## 選擇量測方式

- **冷縮圖**。從根目錄單獨執行 `cargo test --manifest-path src-tauri/Cargo.toml --release --lib tests::cold_gallery_memory_probe -- --ignored --exact --nocapture`。先確認 `src-tauri/src/tests.rs` 的探針仍存在且可用記憶體足夠。預期一項測試、六張合成 24 MP JPEG。取 stderr 的 cold gallery 時間，排除編譯與建檔。探針不輸出峰值記憶體，須另取測試執行檔的工作集或 RSS，避免把 Cargo 編譯峰值算入。合成圖無法代表 RAW 或整個應用。
- **圖庫和換張**。用專用測試庫，冷測每次使用新副本，暖測重用同一份。保留使用者的 .cadris。固定相同滾動、縮放、連續換張順序，區別縮圖、細節、原尺寸到達時刻，記錄晚到舊圖與失敗數。Playwright 模擬 IPC 可驗排程與幾何，原生解碼延遲須用封裝程式量測。
- **記憶體**。分記 Rust、WebView 與 GPU，觀察空載、峰值和工作停止後回落。相同環境每次只切換一個變因，例如 AI、1:1 預載、副螢幕。排程預算並非總行程的上限。

## 定位變慢的階段

從 `src/components/gallery/GalleryView.tsx` 的可見列、`src/lib/thumbnailCache.ts` 的佇列與取消，追到 `src-tauri/src/core/thumbnails/`、`image_budget.rs` 與 `protocol.rs`。單張另看 `GpuLoupeCanvas.tsx`、`src/lib/diagnosticsRunner.ts`、`secondary.rs`。比較解碼等待、傳輸及繪製時間。兼顧方向、ICC、銳利度與 1:1 像素，避免把降低畫質算成等效加速。

回報基準和候選的樣本數、原始時間、中位數、峰值及差異。換張樣本足夠時另列 P95 與計法，樣本少時列各次結果。分清冷暖及平台。缺基準時先記錄現況，沒有實測就標為待量測。
