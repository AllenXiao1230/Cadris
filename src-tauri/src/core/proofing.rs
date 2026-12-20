use crate::{
    core::{
        db::DbState,
        image_budget,
        paths::{image_extension, is_video_extension, library_photo_path},
        thumbnails::build_thumbnail,
    },
    models::{ProofingPackRequest, ProofingPackResult, ThumbnailVariant},
};
use fast_image_resize as fir;
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageEncoder, RgbImage};
use serde::Serialize;
use std::io::Write;
use std::{
    fs,
    io::Cursor,
    path::{Component, Path, PathBuf},
};

const MAX_PROOFING_PHOTOS: usize = 2_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProofingItemPayload {
    id: usize,
    relative_path: String,
    name: String,
    src: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProofingManifestPayload {
    pack_id: String,
    title: String,
    watermark: String,
    items: Vec<ProofingItemPayload>,
}

/// Pure-Rust Base64 encoder (RFC 4648) with zero extra crate dependencies.
pub(crate) fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Escapes JSON so it can be embedded safely inside an HTML `<script>` element without XSS breakout.
pub(crate) fn escape_json_for_script(json: &str) -> String {
    let mut out = String::with_capacity(json.len() + 16);
    for ch in json.chars() {
        match ch {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_html_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Minimal 5x7 ASCII pixel glyph bitmaps for burning crisp watermarks directly into pixels.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x10, 0x1E, 0x01, 0x01, 0x1E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' | '·' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x06, 0x06],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        ':' => [0x00, 0x06, 0x06, 0x00, 0x06, 0x06, 0x00],
        '©' => [0x0E, 0x11, 0x17, 0x14, 0x17, 0x11, 0x0E],
        _ => [0x00; 7],
    }
}

fn blend_pixel(img: &mut RgbImage, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as u32, y as u32);
    if ux >= img.width() || uy >= img.height() {
        return;
    }
    let px = img.get_pixel_mut(ux, uy);
    let inv = 1.0 - alpha;
    px[0] = (f32::from(px[0]) * inv + f32::from(color[0]) * alpha).round() as u8;
    px[1] = (f32::from(px[1]) * inv + f32::from(color[1]) * alpha).round() as u8;
    px[2] = (f32::from(px[2]) * inv + f32::from(color[2]) * alpha).round() as u8;
}

/// Burns a subtle semi-transparent pixel watermark into the bottom-right and center band.
fn burn_watermark(img: &mut RgbImage, text: &str) {
    let label = text.trim();
    let (w, h) = img.dimensions();
    if w < 64 || h < 64 {
        return;
    }
    let scale = ((w.min(h) / 280).clamp(2, 5)) as i32;
    let char_adv = 6 * scale;
    let text_w = (label.chars().count() as i32) * char_adv;
    let text_h = 7 * scale;

    // Subtle translucent horizontal band across center + crisp corner stamp.
    let placements = [
        ((w as i32 - text_w) / 2, (h as i32 - text_h) / 2, 0.24_f32),
        (
            w as i32 - text_w - 16 * scale / 2,
            h as i32 - text_h - 14 * scale / 2,
            0.42_f32,
        ),
    ];

    for (start_x, start_y, alpha) in placements {
        for (idx, ch) in label.chars().enumerate() {
            let bitmap = glyph_5x7(ch);
            let gx = start_x + (idx as i32) * char_adv;
            for (row, &bits) in bitmap.iter().enumerate() {
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        let px = gx + col * scale;
                        let py = start_y + (row as i32) * scale;
                        for dy in 0..scale {
                            for dx in 0..scale {
                                blend_pixel(img, px + dx + 1, py + dy + 1, [0, 0, 0], alpha * 0.55);
                                blend_pixel(img, px + dx, py + dy, [255, 255, 255], alpha);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn render_watermarked_jpeg(
    root: &Path,
    relative_path: &str,
    max_edge: u32,
    watermark: &str,
    db: &DbState,
) -> Result<Vec<u8>, String> {
    let source_path = if let Ok(Some(cached)) = build_thumbnail(
        root,
        relative_path,
        ThumbnailVariant::Detail,
        "quality",
        false,
        Some(db),
    ) {
        PathBuf::from(cached)
    } else {
        library_photo_path(root, relative_path)?
    };

    let reader = image::ImageReader::open(&source_path)
        .map_err(|error| format!("無法開啟影像：{error}"))?
        .with_guessed_format()
        .map_err(|error| format!("無法辨識影像格式：{error}"))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|error| format!("無法建立解碼器：{error}"))?;
    let icc = decoder.icc_profile().map_err(|e| e.to_string())?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let (_permit, decoded) = image_budget::decode(decoder, orientation)
        .ok_or_else(|| "影像解碼失敗或超出記憶體限制".to_string())?;

    let rgb = match decoded {
        DynamicImage::ImageRgb8(buf) => buf,
        other => other.into_rgb8(),
    };
    let (w, h) = rgb.dimensions();
    let longest = w.max(h).max(1);
    let mut final_rgb = if longest > max_edge {
        let ratio = f64::from(max_edge) / f64::from(longest);
        let dst_w = ((f64::from(w) * ratio).round() as u32).max(1);
        let dst_h = ((f64::from(h) * ratio).round() as u32).max(1);
        let src_img = fir::images::Image::from_vec_u8(w, h, rgb.into_raw(), fir::PixelType::U8x3)
            .map_err(|error| format!("縮放準備失敗：{error}"))?;
        let mut dst_img = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x3);
        let mut resizer = fir::Resizer::new();
        resizer
            .resize(
                &src_img,
                &mut dst_img,
                &fir::ResizeOptions::new()
                    .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3)),
            )
            .map_err(|error| format!("影像縮放失敗：{error}"))?;
        RgbImage::from_raw(dst_w, dst_h, dst_img.into_vec())
            .ok_or_else(|| "建立縮放影像失敗".to_string())?
    } else {
        rgb
    };

    let srgb = moxcms::ColorProfile::new_srgb();
    if let Some(bytes) = icc {
        use moxcms::{ColorProfile, Layout, TransformOptions};
        let profile =
            ColorProfile::new_from_slice(&bytes).map_err(|e| format!("ICC 無法解析：{e}"))?;
        let transform = profile
            .create_transform_8bit(Layout::Rgb, &srgb, Layout::Rgb, TransformOptions::default())
            .map_err(|e| format!("色彩轉換失敗：{e}"))?;
        let stride = final_rgb.width() as usize * 3;
        let mut converted = vec![0; stride];
        for row in final_rgb.as_mut().chunks_exact_mut(stride) {
            transform
                .transform(row, &mut converted)
                .map_err(|e| e.to_string())?;
            row.copy_from_slice(&converted);
        }
    }
    if !watermark.trim().is_empty() {
        burn_watermark(&mut final_rgb, watermark);
    }

    let mut jpeg_bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_bytes), 82);
    encoder
        .set_icc_profile(srgb.encode().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    encoder
        .encode_image(&DynamicImage::ImageRgb8(final_rgb))
        .map_err(|error| format!("JPEG 編碼失敗：{error}"))?;
    Ok(jpeg_bytes)
}

fn render_proofing_html(manifest: &ProofingManifestPayload) -> Result<String, String> {
    let raw_json = serde_json::to_string(manifest)
        .map_err(|error| format!("無法序列化挑片包資料：{error}"))?;
    let safe_json = escape_json_for_script(&raw_json);
    let safe_title = escape_html_text(&manifest.title);

    Ok(format!(
        r#"<!DOCTYPE html>
<html lang="zh-Hant">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{safe_title} — Cadris 離線客戶挑片包</title>
<style>
:root{{--bg:#0d1117;--panel:#161b22;--card:#1c232d;--border:#2d3644;--ink:#f0f6fc;--muted:#8b949e;--accent:#58a6ff;--keep:#3fb950;--star:#d29922}}
*{{box-sizing:border-box}}
body{{margin:0;background:var(--bg);color:var(--ink);font-family:-apple-system,BlinkMacSystemFont,"Segoe UI","Noto Sans TC",sans-serif}}
header{{position:sticky;top:0;z-index:20;display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:12px;padding:14px 20px;background:rgba(13,17,23,.92);backdrop-filter:blur(12px);border-bottom:1px solid var(--border)}}
h1{{margin:0;font-size:18px}}
.sub{{color:var(--muted);font-size:12px}}
.controls{{display:flex;flex-wrap:wrap;gap:8px;align-items:center}}
button{{border:1px solid var(--border);background:var(--panel);color:var(--ink);border-radius:999px;padding:7px 14px;font-size:13px;font-weight:600;cursor:pointer}}
button.active{{border-color:var(--accent);background:rgba(88,166,255,.18)}}
button.primary{{border-color:var(--keep);background:var(--keep);color:#09110c}}
main{{display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:14px;padding:18px 20px 64px}}
.card{{background:var(--card);border:1px solid var(--border);border-radius:14px;overflow:hidden;display:flex;flex-direction:column}}
.card.keep{{border-color:var(--keep);box-shadow:0 0 0 1px var(--keep)}}
.thumb-wrap{{position:relative;aspect-ratio:3/2;background:#080a0e;overflow:hidden;cursor:pointer}}
.thumb-wrap img{{width:100%;height:100%;object-fit:contain;display:block;user-select:none}}
.wm-tag{{position:absolute;inset:auto 8px 6px auto;font-size:10px;color:rgba(255,255,255,.55);pointer-events:none;text-shadow:0 1px 2px rgba(0,0,0,.8)}}
.meta{{padding:10px 12px;display:grid;gap:8px}}
.name{{font-size:12px;color:var(--muted);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
.row{{display:flex;align-items:center;justify-content:space-between;gap:6px}}
.stars{{display:flex;gap:2px}}
.star-btn{{padding:2px 5px;border-radius:6px;font-size:13px;border-color:transparent;background:transparent;color:var(--muted)}}
.star-btn.on{{color:var(--star)}}
.note-input{{width:100%;padding:6px 8px;border:1px solid var(--border);border-radius:8px;background:var(--panel);color:var(--ink);font-size:12px}}
.lightbox{{position:fixed;inset:0;z-index:50;background:rgba(6,8,12,.95);display:none;flex-direction:column}}
.lightbox.open{{display:flex}}
.lb-top{{display:flex;justify-content:space-between;align-items:center;padding:12px 18px;border-bottom:1px solid var(--border)}}
.lb-stage{{flex:1;display:grid;place-items:center;padding:16px;overflow:hidden;position:relative}}
.lb-stage img{{max-width:100%;max-height:100%;object-fit:contain;border-radius:8px}}
.lb-foot{{display:flex;flex-wrap:wrap;justify-content:center;align-items:center;gap:10px;padding:12px 18px;border-top:1px solid var(--border)}}
.lb-foot input{{width:min(360px,80vw)}}
</style>
</head>
<body>
<header>
  <div>
    <h1 id="pack-title"></h1>
    <div class="sub" id="pack-stats"></div>
  </div>
  <div class="controls">
    <button type="button" id="f-all" class="active">全部</button>
    <button type="button" id="f-keep">已精選</button>
    <button type="button" id="f-note">有留言</button>
    <button type="button" id="btn-export" class="primary">下載挑片清單 (.json)</button>
  </div>
</header>
<main id="grid"></main>
<div class="lightbox" id="lb" role="dialog" aria-modal="true">
  <div class="lb-top">
    <span id="lb-name"></span>
    <div class="controls">
      <button type="button" id="lb-prev">← 上一張</button>
      <button type="button" id="lb-next">下一張 →</button>
      <button type="button" id="lb-close">關閉 (Esc)</button>
    </div>
  </div>
  <div class="lb-stage"><img id="lb-img" alt=""></div>
  <div class="lb-foot">
    <button type="button" id="lb-keep">精選 (Z)</button>
    <div class="stars" id="lb-stars"></div>
    <input type="text" id="lb-note" maxlength="2048" class="note-input" placeholder="輸入修圖或挑選備註…">
  </div>
</div>
<script>
const PACK = {safe_json};
const STORAGE_KEY = "cadris-proofing:" + PACK.packId;
let state = {{}};
try {{ state = JSON.parse(localStorage.getItem(STORAGE_KEY) || "{{}}") || {{}}; }} catch {{ state = {{}}; }}
let filter = "all";
let lbIndex = -1;
const getEntry = (p) => state[p] || {{ decision: "unreviewed", rating: 0, note: "" }};
const saveState = () => {{ try {{ localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); }} catch {{}} }};
const setEntry = (p, patch) => {{ state[p] = Object.assign({{ decision: "unreviewed", rating: 0, note: "" }}, state[p], patch); saveState(); updateStats(); }};

document.getElementById("pack-title").textContent = PACK.title;

function visibleItems() {{
  return PACK.items.filter((item) => {{
    const e = getEntry(item.relativePath);
    if (filter === "keep") return e.decision === "keep";
    if (filter === "note") return Boolean(e.note && e.note.trim());
    return true;
  }});
}}

function updateStats() {{
  let kept = 0, rated = 0, noted = 0;
  for (const item of PACK.items) {{
    const e = getEntry(item.relativePath);
    if (e.decision === "keep") kept++;
    if (e.rating > 0) rated++;
    if (e.note && e.note.trim()) noted++;
  }}
  document.getElementById("pack-stats").textContent =
    "共 " + PACK.items.length + " 張 · 已精選 " + kept + " 張 · 已評等 " + rated + " 張 · 留言 " + noted + " 則（100% 離線操作，完成後請點右側下載 JSON 回傳攝影師）";
}}

function renderGrid() {{
  const grid = document.getElementById("grid");
  grid.textContent = "";
  const list = visibleItems();
  list.forEach((item, idx) => {{
    const e = getEntry(item.relativePath);
    const card = document.createElement("article");
    card.className = e.decision === "keep" ? "card keep" : "card";
    const wrap = document.createElement("div");
    wrap.className = "thumb-wrap";
    wrap.onclick = () => openLightbox(idx);
    const img = document.createElement("img");
    img.src = item.src;
    img.alt = item.name;
    img.loading = "lazy";
    wrap.appendChild(img);
    if (PACK.watermark) {{
      const wm = document.createElement("span");
      wm.className = "wm-tag";
      wm.textContent = PACK.watermark;
      wrap.appendChild(wm);
    }}
    const meta = document.createElement("div");
    meta.className = "meta";
    const nm = document.createElement("div");
    nm.className = "name";
    nm.textContent = item.name;
    const row = document.createElement("div");
    row.className = "row";
    const keepBtn = document.createElement("button");
    keepBtn.type = "button";
    keepBtn.className = e.decision === "keep" ? "primary" : "";
    keepBtn.textContent = e.decision === "keep" ? "✓ 已精選" : "精選";
    keepBtn.onclick = () => {{
      setEntry(item.relativePath, {{ decision: e.decision === "keep" ? "unreviewed" : "keep" }});
      renderGrid();
    }};
    const stars = document.createElement("div");
    stars.className = "stars";
    for (let s = 1; s <= 5; s++) {{
      const sb = document.createElement("button");
      sb.type = "button";
      sb.className = s <= e.rating ? "star-btn on" : "star-btn";
      sb.textContent = "★";
      sb.onclick = () => {{
        setEntry(item.relativePath, {{ rating: e.rating === s ? 0 : s }});
        renderGrid();
      }};
      stars.appendChild(sb);
    }}
    row.appendChild(keepBtn);
    row.appendChild(stars);
    const note = document.createElement("input");
    note.type = "text";
    note.className = "note-input";
    note.placeholder = "留言備註…";
    note.maxLength = 2048;
    note.value = e.note || "";
    note.oninput = () => setEntry(item.relativePath, {{ note: note.value }});
    meta.appendChild(nm);
    meta.appendChild(row);
    meta.appendChild(note);
    card.appendChild(wrap);
    card.appendChild(meta);
    grid.appendChild(card);
  }});
  updateStats();
}}

function renderLightbox() {{
  const list = visibleItems();
  if (lbIndex < 0 || lbIndex >= list.length) {{ closeLightbox(); return; }}
  const item = list[lbIndex];
  const e = getEntry(item.relativePath);
  document.getElementById("lb-name").textContent = (lbIndex + 1) + " / " + list.length + " · " + item.name;
  document.getElementById("lb-img").src = item.src;
  const keepBtn = document.getElementById("lb-keep");
  keepBtn.className = e.decision === "keep" ? "primary" : "";
  keepBtn.textContent = e.decision === "keep" ? "✓ 已精選 (Z)" : "精選 (Z)";
  keepBtn.onclick = () => {{
    setEntry(item.relativePath, {{ decision: e.decision === "keep" ? "unreviewed" : "keep" }});
    renderLightbox();
    renderGrid();
  }};
  const stars = document.getElementById("lb-stars");
  stars.textContent = "";
  for (let s = 1; s <= 5; s++) {{
    const sb = document.createElement("button");
    sb.type = "button";
    sb.className = s <= e.rating ? "star-btn on" : "star-btn";
    sb.textContent = "★";
    sb.onclick = () => {{
      setEntry(item.relativePath, {{ rating: e.rating === s ? 0 : s }});
      renderLightbox();
      renderGrid();
    }};
    stars.appendChild(sb);
  }}
  const note = document.getElementById("lb-note");
  note.value = e.note || "";
  note.oninput = () => {{ setEntry(item.relativePath, {{ note: note.value }}); }};
}}

function openLightbox(idx) {{ lbIndex = idx; document.getElementById("lb").classList.add("open"); renderLightbox(); }}
function closeLightbox() {{ lbIndex = -1; document.getElementById("lb").classList.remove("open"); renderGrid(); }}

document.getElementById("lb-close").onclick = closeLightbox;
document.getElementById("lb-prev").onclick = () => {{ if (lbIndex > 0) {{ lbIndex--; renderLightbox(); }} }};
document.getElementById("lb-next").onclick = () => {{ const l = visibleItems(); if (lbIndex < l.length - 1) {{ lbIndex++; renderLightbox(); }} }};

["all","keep","note"].forEach((f) => {{
  document.getElementById("f-" + f).onclick = () => {{
    filter = f;
    ["all","keep","note"].forEach((x) => document.getElementById("f-" + x).classList.toggle("active", x === f));
    renderGrid();
  }};
}});

document.addEventListener("keydown", (ev) => {{
  if (lbIndex < 0) return;
  if (ev.target && ev.target.tagName === "INPUT") return;
  if (ev.key === "Escape") closeLightbox();
  else if (ev.key === "ArrowLeft" && lbIndex > 0) {{ lbIndex--; renderLightbox(); }}
  else if (ev.key === "ArrowRight") {{ const l = visibleItems(); if (lbIndex < l.length - 1) {{ lbIndex++; renderLightbox(); }} }}
  else if (ev.key.toLowerCase() === "z") document.getElementById("lb-keep").click();
  else if (ev.key >= "0" && ev.key <= "5") {{
    const l = visibleItems();
    if (l[lbIndex]) {{ setEntry(l[lbIndex].relativePath, {{ rating: Number(ev.key) }}); renderLightbox(); }}
  }}
}});

document.getElementById("btn-export").onclick = () => {{
  const decisions = PACK.items.map((item) => {{
    const e = getEntry(item.relativePath);
    return {{ relativePath: item.relativePath, decision: e.decision, rating: e.rating, note: e.note || "" }};
  }}); // A second response must also represent deselections and cleared notes.
  const payload = {{ tool: "Cadris Client Proofing Pack", packId: PACK.packId, title: PACK.title, exportedAt: new Date().toISOString(), decisions }};
  const blob = new Blob([JSON.stringify(payload, null, 2)], {{ type: "application/json" }});
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = (PACK.title || "cadris-proofing").replace(/[^a-zA-Z0-9\u4e00-\u9fff_-]/g, "_") + "-selections.json";
  a.click();
  URL.revokeObjectURL(url);
}};

renderGrid();
</script>
</body>
</html>
"#
    ))
}

pub fn export_proofing_pack_impl(
    root: &Path,
    request: ProofingPackRequest,
    db: &DbState,
) -> Result<ProofingPackResult, String> {
    super::delivery::proof(db, root, request)
}

fn preview(
    batch: &super::delivery::Batch<'_>,
    item: &super::delivery::Item,
    dir: &Path,
    edge: u32,
    watermark: &str,
) -> Result<(Vec<u8>, PathBuf), String> {
    batch.source(item)?;
    let cache_path = |digest: &str| dir.join(format!("{}-{}-{digest}.jpg", batch.id, item.seq));
    if let Some(hash) = item
        .checkpoint
        .as_deref()
        .filter(|s| s.len() == 64 && s.bytes().all(|v| v.is_ascii_hexdigit()))
    {
        let path = cache_path(hash);
        if path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file() && m.len() <= 16 * 1024 * 1024)
        {
            if let Ok(bytes) = fs::read(&path) {
                if blake3::hash(&bytes).to_hex().as_str() == hash {
                    batch.record(item, "ready", None, None, None)?;
                    return Ok((bytes, path));
                }
            }
        }
    }
    let bytes = render_watermarked_jpeg(batch.root, &item.path, edge, watermark, batch.db)?;
    let digest = blake3::hash(&bytes).to_hex().to_string();
    let path = cache_path(&digest);
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(&bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    // Only cache files in the private state directory may be replaced.
    tmp.persist(&path).map_err(|e| e.to_string())?;
    batch.record(item, "ready", None, Some(&digest), None)?;
    Ok((bytes, path))
}

pub(super) fn render_batch(
    batch: &super::delivery::Batch<'_>,
) -> Result<ProofingPackResult, String> {
    let root = batch.root;
    let db = batch.db;
    let super::delivery::Options::Proof {
        mode,
        title,
        watermark,
        edge,
    } = &batch.options
    else {
        return Err("不是挑片包".into());
    };
    if batch.items.len() > MAX_PROOFING_PHOTOS
        || !matches!(mode.as_str(), "folder" | "single-html")
        || batch.id.len() != 32
        || !batch.id.bytes().all(|v| v.is_ascii_hexdigit())
    {
        return Err("挑片包設定無效".into());
    }
    let trimmed_dest = batch.destination.trim();
    if trimmed_dest.is_empty() || trimmed_dest.contains('\0') {
        return Err("請選擇有效的挑片包輸出位置".into());
    }
    let destination = PathBuf::from(trimmed_dest);
    if destination
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("挑片包輸出路徑不得包含上層目錄跳脫".into());
    }
    if let Ok(meta) = fs::symlink_metadata(&destination) {
        if meta.file_type().is_symlink() {
            return Err("拒絕覆寫符號連結目的地".into());
        }
    }

    let max_edge = (*edge).clamp(640, 1920);
    let mode = mode.as_str();
    if mode == "single-html" {
        let ext = destination
            .extension()
            .and_then(|v| v.to_str())
            .map(|v| v.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("html" | "htm")) {
            return Err("單檔挑片包僅支援 .html 或 .htm 副檔名".into());
        }
    }

    let title = if title.trim().is_empty() {
        "Cadris 客戶挑片包".to_string()
    } else {
        title.trim().chars().take(120).collect()
    };
    let watermark = watermark.trim().to_ascii_uppercase();
    if watermark.chars().count() > 48
        || watermark
            .chars()
            .any(|c| c != ' ' && glyph_5x7(c) == [0; 7])
    {
        return Err("浮水印限 48 字，請使用英文字母、數字、空格及 - . · / : ©".into());
    }

    batch.bind()?;
    let mut items = Vec::new();
    let mut skipped = 0usize;

    // Always reserve a fresh folder. Only expose its index after all images are complete.
    let folder = if mode == "folder" {
        fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
        let reserved = tempfile::Builder::new()
            .prefix("Cadris-Proof-")
            .tempdir_in(&destination)
            .map_err(|e| e.to_string())?;
        fs::create_dir(reserved.path().join("images")).map_err(|e| e.to_string())?;
        Some(reserved)
    } else {
        None
    };
    let images_dir = folder.as_ref().map(|f| f.path().join("images"));
    let pack_id = batch.id.clone();
    let mut mappings = Vec::new();
    let location = &batch.location;
    let state =
        super::paths::ensure_destination_parent(&location.state, Path::new("delivery-previews"))?;
    let mut cached = Vec::new();
    let mut failures = 0;
    for item in &batch.items {
        batch.check()?;
        if image_extension(Path::new(&item.original)).is_some_and(|ext| is_video_extension(&ext)) {
            skipped += 1;
            batch.record(item, "done", None, None, None)?;
            continue;
        }
        let (jpeg, path) = match preview(batch, item, &state, max_edge, &watermark) {
            Ok(v) => v,
            Err(e) => {
                batch.record(item, "failed", None, None, Some(&e))?;
                failures += 1;
                continue;
            }
        };
        cached.push(path);
        let id = item.seq as usize;
        let name = Path::new(&item.original)
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or("無效檔名")?
            .to_owned();
        let photo_id = item.id.clone();
        let digest = item.digest.clone();
        let src = if let Some(ref dir) = images_dir {
            let file_name = format!("{id:04}.jpg");
            let img_path = dir.join(&file_name);
            let mut file = fs::File::create_new(&img_path).map_err(|e| e.to_string())?;
            file.write_all(&jpeg)
                .and_then(|_| file.sync_all())
                .map_err(|e| format!("無法寫入挑片縮圖：{e}"))?;
            format!("./images/{file_name}")
        } else {
            format!("data:image/jpeg;base64,{}", encode_base64(&jpeg))
        };
        mappings.push((id.to_string(), photo_id, digest));
        items.push(ProofingItemPayload {
            id,
            relative_path: id.to_string(),
            name,
            src,
        });
    }

    batch.check()?;
    if failures > 0 {
        return Err(format!(
            "{failures} 張照片未完成。已保留進度，請從交付紀錄重試。"
        ));
    }
    if items.is_empty() {
        return Err("沒有可匯出的有效照片（影片會自動略過）".into());
    }

    let html = render_proofing_html(&ProofingManifestPayload {
        pack_id: pack_id.clone(),
        title,
        watermark,
        items,
    })?;
    let output_path = folder
        .as_ref()
        .map(|dir| dir.path().join("index.html"))
        .unwrap_or(destination);
    let mut draft = tempfile::NamedTempFile::new_in(output_path.parent().ok_or("無效輸出位置")?)
        .map_err(|e| e.to_string())?;
    draft
        .write_all(html.as_bytes())
        .and_then(|_| draft.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    batch.check()?;
    db.with_manifest(root, |conn, _| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for (item, photo_id, digest) in mappings {
            tx.execute(
                "INSERT OR IGNORE INTO proof_items(pack,item,photo_id,digest) VALUES(?1,?2,?3,?4)",
                [&pack_id, &item, &photo_id, &digest],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    })?;
    crate::core::paths::persist_named_temp_noclobber(draft, &output_path)
        .map_err(|e| format!("無法發布挑片包，請選擇尚未使用的檔名：{e}"))?;
    if let Some(folder) = folder {
        let _ = folder.keep();
    }
    if batch.check().is_ok() {
        for path in cached {
            let _ = fs::remove_file(path);
        }
    }
    let exported = batch.items.len().saturating_sub(skipped);
    Ok(ProofingPackResult {
        output_path: output_path.to_string_lossy().into_owned(),
        exported,
        skipped,
        mode: mode.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_script_escaping_are_exact() {
        assert_eq!(encode_base64(b"Cadris"), "Q2Fkcmlz");
        assert_eq!(encode_base64(b"hi"), "aGk=");
        assert_eq!(encode_base64(b"a"), "YQ==");
        let escaped = escape_json_for_script(r#"{"title":"</script><img src=x>&"}"#);
        assert!(!escaped.contains("</script>"));
        assert!(escaped.contains("\\u003c/script\\u003e"));
        assert!(escaped.contains("\\u0026"));
    }

    #[test]
    fn exports_single_html_and_folder_proofing_packs() {
        let dir = std::env::temp_dir().join(format!(
            "cadris-proofing-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let lib_dir = dir.join("lib");
        fs::create_dir_all(&lib_dir).expect("create lib");

        let img = RgbImage::from_pixel(320, 200, image::Rgb([48, 96, 160]));
        img.save(lib_dir.join("shot_01.jpg")).expect("save jpg");

        let db = DbState::default();
        let hash = crate::core::paths::file_blake3_hex(&lib_dir.join("shot_01.jpg")).unwrap();
        db.with_manifest(&lib_dir, |conn, _| {
            conn.execute(
                "INSERT INTO portable_photos VALUES('shot_01.jpg','photo',?1)",
                [hash],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let html_out = dir.join("client-proof.html");
        let single_res = export_proofing_pack_impl(
            &lib_dir,
            ProofingPackRequest {
                relative_paths: vec!["shot_01.jpg".into()],
                destination: html_out.to_string_lossy().into_owned(),
                title: "Wedding </script> Test".into(),
                watermark_text: "PROOF 2026".into(),
                max_edge: 800,
                mode: "single-html".into(),
            },
            &db,
        )
        .expect("single html export");
        assert_eq!(single_res.exported, 1);
        let html = fs::read_to_string(&html_out).expect("read html");
        assert!(html.contains("data:image/jpeg;base64,"));
        assert!(!html.contains("Wedding </script> Test"));

        let folder_out = dir.join("pack-folder");
        fs::create_dir_all(folder_out.join("images")).unwrap();
        fs::write(folder_out.join("images/0001.jpg"), b"mine").unwrap();
        fs::write(folder_out.join("index.html"), b"mine").unwrap();
        let folder_res = export_proofing_pack_impl(
            &lib_dir,
            ProofingPackRequest {
                relative_paths: vec!["shot_01.jpg".into()],
                destination: folder_out.to_string_lossy().into_owned(),
                title: "Portrait Session".into(),
                watermark_text: "SAMPLE".into(),
                max_edge: 800,
                mode: "folder".into(),
            },
            &db,
        )
        .expect("folder export");
        assert_eq!(folder_res.exported, 1);
        assert_eq!(fs::read(folder_out.join("index.html")).unwrap(), b"mine");
        assert_eq!(
            fs::read(folder_out.join("images/0001.jpg")).unwrap(),
            b"mine"
        );
        let index = Path::new(&folder_res.output_path);
        assert!(index.is_file());
        let jpeg = fs::read(index.parent().unwrap().join("images/0001.jpg")).unwrap();
        assert!(crate::core::color::extract_jpeg_icc_profile(&jpeg).is_some());
        assert!(html.contains("packId"));
        assert!(!html.contains("filter((d) => d.decision"));
        let comment = |choice: &str| {
            let pack = html
                .split("\"packId\":\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            serde_json::json!({"tool":"Cadris Client Proofing Pack","packId":pack,
                "decisions":[{"relativePath":"1","decision":choice,"rating":0,"note":""}]})
            .to_string()
        };
        db.with_manifest(&lib_dir,|c,_|{
           c.execute("INSERT INTO library_photos(relative_path,name,extension,size,modified_at,indexed_at) VALUES('shot_01.jpg','shot_01','jpg',1,1,1)",[]).unwrap();
           for choice in ["keep","unreviewed"]{
             let raw=comment(choice);
             let preview=crate::core::export::client_feedback(c,Some(&raw),None)?.unwrap();
             let confirm=serde_json::to_value(&preview).unwrap();
             crate::core::export::client_feedback(c,Some(&raw),confirm["token"].as_str())?;
             let view=crate::core::replies::comparison(c,None)?;
             assert_eq!(serde_json::to_value(view).unwrap()["rows"][0]["client"]["decision"],choice);
           }
           Ok(())
        }).unwrap();
        drop(db);

        let _ = fs::remove_dir_all(&dir);
    }
}
