---
name: cadris-metadata-color
description: 檢查或修改 Cadris 的 XMP 非破壞合併、ICC 廣色域保留、EXIF/MakerNotes 邊界解析、GPS、macOS Finder xattr 標籤與 Proofing HTML 匯出。
---

# Cadris 中繼資料與色彩管線

修改攝影中繼資料或色彩保留前，先鎖定對應檔案，絕不破壞使用者既有編輯（Lightroom/ACR 參數、其他 app 的 Finder 標籤、原檔 EXIF）。

## 必守不變量

- **XMP 非破壞合併**（`src-tauri/src/core/export.rs`）：以 `quick-xml` 走讀既有 `.xmp`，必須完整保留 `crs:*`、自訂命名空間與次要 `rdf:Description`，僅更新 `xmp:Rating`、`xmp:Label`、`dc:description`、`dc:subject`、`lr:hierarchicalSubject` 與 `photoshop:*` / `dc:creator` / `dc:rights`，並移除衝突的舊子節點。外部 JSON 匯入須對 `iptc` 與 `note` 濾除控制字元並限制長度。
- **ICC 廣色域與色彩空間**（`src-tauri/src/core/color.rs`、`core/thumbnails/decode.rs`、`core/raw_engine.rs`）：保留 Display P3、Adobe RGB、ProPhoto RGB 的 ICC profile 寫入 JPEG/PNG 縮圖與原圖快取；驗證 `detect_color_space_from_head` 與 `parse_icc_description`。
- **EXIF / MakerNotes / RAW 邊界讀取**（`core/thumbnails/raw_preview.rs`、`core/makernotes.rs`、`core/scan.rs`、`core/geo.rs`）：禁止將整顆 50–120 MB RAW 讀進記憶體解析 EXIF；必須經 `read_bounded_exif`（上限 2 MiB）或 seek 式 `read_raw_exif_orientation`（支援 TIFF/DNG/NEF/ARW/CR2、Canon CR3 `CMT1` box 與 Fujifilm RAF 內嵌 JPEG）。`create_rust_thumbnail` 不可解碼 `RAW_EXTENSIONS`，避免將 TIFF-RAW 的 160×120 IFD0 縮圖誤當成 Original。MakerNotes 支援 Sony/Canon/Nikon/Fujifilm，解碼失敗時安全退回 `None`。
- **Finder 原生標籤與 Proofing HTML**（`core/sync.rs`、`core/proofing.rs`）：macOS `com.apple.metadata:_kMDItemUserTags` 必須讀出既有 plist、保留非 `Cadris:` 標籤後合併回寫；離線選片包 HTML 內嵌所有使用者文字（檔名、備註、關鍵字、IPTC）一律經 HTML escape 且不可載入遠端資源。

## 驗證方式

執行 `cargo test --manifest-path src-tauri/Cargo.toml --lib tests::` 篩選 `xmp`、`icc`、`makernote`、`iptc`、`color_label`、`raw_tiff`、`json_import` 案例；有新格式時以合成最小二進位測項涵蓋 roundtrip 與畸形輸入。
