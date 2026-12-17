---
name: cadris-offline-ai
description: 檢查或修改 Cadris 的離線 ONNX AI 推論（品質/眼睛/美學、SigLIP 2 語意搜尋與向量聚類、SCRFD/ArcFace 人臉分群）、模型下載校驗與 SQLite 向量快取。
---

# Cadris 離線 AI 與 ONNX 推論

Cadris 的 AI 推論完全離線執行，使用固定版本的 `ort = "=2.0.0-rc.15"`。改動任何模型規格、推論管線或 SQLite 快取前，先核對下列不變量：

## 模組對應

- **模型管理與安全下載**（`src-tauri/src/core/ai.rs`、`core/semantic.rs`、`core/faces.rs`）：所有模型皆在本地應用資料夾下載，下載前先取 `download_lock`（防止併發覆寫或與刪除競態），檢查 HTTP `is_success()`、精確位元組長度（`size_bytes`）與完整 **BLAKE3** 雜湊，透過暫存檔原子落盤；`is_installed` 與 `delete_model` 一律以 `symlink_metadata` 拒絕符號連結，並以窮舉 `match` 對應 `(AiTier, ModelRole)`，不可使用 `.expect()`。
- **Producer-Consumer 512px 解碼與品質分析**（`core/assistance.rs`）：縮圖/RAW 解碼與 ONNX 推論透過有界通道解耦，避免同時持有過多全尺寸像素緩衝；尊重 `image_budget` 與既有 `ai_assistance_cache`（依檔案 `size` + `modified_at` 失效）。
- **SigLIP 2 語意搜尋與 f16 向量快取**（`core/semantic.rs`、`core/db.rs`）：向量以 `f16`（2 bytes/dim）存於 `ai_semantic_embeddings`，依 `SEMANTIC_MODEL_SIGNATURE` 區隔舊模型並追蹤 `legacy_embeddings`；查詢與聚類前須確認維度一致且已 L2 正規化。
- **人臉偵測、對齊與分群**（`core/faces.rs`）：SCRFD 偵測 5 點關鍵點 -> Umeyama 仿射對齊至 112×112 -> ArcFace 輸出 512 維單位向量；注意 macOS CoreML、Windows DirectML 與 Linux CPU Execution Provider 的 fallback 與批次大小限制，勿複製整座 ONNX Session。

## 驗證方式

1. 離線單元測試：`cargo test --manifest-path src-tauri/Cargo.toml --lib` 篩選 `ai_`、`semantic`、`face`、`siglip2`。
2. 實機模型驗證（需本機模型檔，預設自動略過）：依序以 `CADRIS_TEST_LIVE_DOWNLOAD=1`、`CADRIS_TEST_SEMANTIC_MODELS_DIR=<dir>`、`CADRIS_TEST_FACE_MODELS_DIR=<dir>` 執行對應整合測試。
3. 確認 `ort` 版本釘選與 `Cargo.lock` 未意外升級。
