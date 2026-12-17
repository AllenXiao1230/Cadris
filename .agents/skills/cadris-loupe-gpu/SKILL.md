---
name: cadris-loupe-gpu
description: 檢查或修改 Cadris 單張檢視（Loupe）、1:1 與 200% 縮放幾何、WebGL2 Shader 診斷疊層、Liquid Glass 光學、雙視窗同步或 cadris-photo:// 協議圖片載入。
---

# Cadris 單張檢視與 GPU 渲染

修改單張看圖、縮放、WebGL2 著色器或玻璃視覺效果時，同時兼顧像素精度（Retina DPR）、WebKit/WKWebView 相容性與不破壞 60fps 換張流暢度。

## 核心路徑與不變量

- **縮放與 DPR 1:1 幾何**（`src/lib/loupe.ts`、`src/hooks/useViewportPanZoom.ts`、`src/components/review/LoupeView.tsx`）：縮放基準一律以圖片真實像素（`naturalWidth` × `naturalHeight`）搭配 `window.devicePixelRatio` 計算 1:1 比例，最大縮放倍率鎖定於 `LOUPE_MAX_ACTUAL_SCALE = 2`（200%）。不可在縮放/平移期間建立未使用的互動 state 觸發整樹重繪，並確保彈窗開啟時不搶走焦點。
- **WebGL2 Shader 與 Context 復原**（`src/lib/gpuLoupe.ts`、`src/components/review/GpuLoupeCanvas.tsx`、`src/lib/diagnosticsRunner.ts`）：`GpuLoupeCanvas` 在 `gl.isContextLost()`、`!image.complete` 或 `naturalWidth < 2` 等暫態不得永久呼叫 `onSupportChange(false)` 停用 GPU 路徑；確認 `webglcontextlost` / `webglcontextrestored` 事件與過曝/欠曝/峰值對焦 shader 色彩一致。
- **`cadris-photo://` 協議與 Canvas 不受污染**（`src-tauri/src/core/protocol.rs`、`src/lib/thumbnailCache.ts`）：協議回應須帶 `Access-Control-Allow-Origin` 與 `crossOrigin="anonymous"`，確保 WebGL2 `texImage2D` 與直方圖/診斷像素讀取不被 CORS taint；`<= 4 MiB` 的已快取小檔走直接讀取以避開 `image_budget` 鎖定，背景快取修剪須同步呼叫 `PreviewState::evict_preview_paths`。
- **Liquid Glass 與主副視窗**（`src/lib/glassOptics.ts`、`src/styles/App.css`、`src/components/review/SecondaryLoupeApp.tsx`、`src-tauri/src/core/secondary.rs`）：所有彈窗容器加上 `data-glass-host=""`，色彩一律使用 CSS 變數（通過 `pnpm test:contrast`）；`SecondaryLoupeApp` 初次讀取狀態須防範與即時 `cadris://secondary-loupe-sync` 事件的競態覆蓋，並考量主副螢幕不同 DPR。

## 驗證方式

執行 `pnpm test src/lib/loupe.test.ts src/lib/gpuLoupe.test.ts src/components/review/LoupeView.test.tsx` 與 `pnpm test:contrast`；涉及 macOS WKWebView 或 WebKit 行為時以 `CADRIS_WEBKIT=1 pnpm test:e2e` 驗證。
