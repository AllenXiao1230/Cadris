use crate::{
    core::{
        ai::{AiState, AiTier, FaceBox, LoadedOnnxModels},
        db::{
            read_ai_assistance_cache, read_indexed_photos, upsert_ai_assistance_cache,
            CachedAssistanceFrame, DbState,
        },
        paths::{library_photo_path, modified_at, unique_library_paths, worker_count},
        thumbnails::{
            extract_embedded_jpeg_preview, read_raw_exif_orientation, thumbnail_path,
            valid_thumbnail_cache,
        },
    },
    models::{AiAnalysisProgress, AssistanceResult, FaceFocusMetric, ThumbnailVariant},
};
use fast_image_resize as fir;
use image::ImageDecoder;
use rayon::{prelude::*, ThreadPool, ThreadPoolBuilder};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::Emitter;

const ANALYSIS_MAX_EDGE: u32 = 512;

static AI_POOL: LazyLock<ThreadPool> = LazyLock::new(|| {
    ThreadPoolBuilder::new()
        .num_threads(worker_count(4))
        .thread_name(|index| format!("cadris-ai-{index}"))
        .build()
        .expect("建立 Cadris AI 分析執行緒池失敗")
});

thread_local! {
    static ANALYSIS_RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}

fn preferred_analysis_source(root: &Path, relative_path: &str, original: &Path) -> PathBuf {
    if let Ok(metadata) = fs::metadata(original) {
        let size = metadata.len();
        let mtime = modified_at(&metadata);
        // Prefer >=512px cached previews (Detail or balanced/quality Grid) to keep sharpness scoring consistent.
        for (variant, profile) in [
            (ThumbnailVariant::Detail, "balanced"),
            (ThumbnailVariant::Detail, "quality"),
            (ThumbnailVariant::Detail, "speed"),
            (ThumbnailVariant::Grid, "quality"),
            (ThumbnailVariant::Grid, "balanced"),
        ] {
            let candidate = thumbnail_path(root, relative_path, size, mtime, variant, profile);
            if valid_thumbnail_cache(&candidate) {
                return candidate;
            }
        }
    }
    original.to_path_buf()
}

fn decode_rgb_for_analysis(path: &Path) -> Option<image::RgbImage> {
    let decoded = decode_dynamic_image(path).or_else(|| {
        let embedded = extract_embedded_jpeg_preview(path, 320, Some(ANALYSIS_MAX_EDGE))?;
        let reader = image::ImageReader::new(Cursor::new(embedded))
            .with_guessed_format()
            .ok()?;
        let mut decoder = reader.into_decoder().ok()?;
        let orientation = match decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms)
        {
            image::metadata::Orientation::NoTransforms => read_raw_exif_orientation(path)
                .unwrap_or(image::metadata::Orientation::NoTransforms),
            embedded_orientation => embedded_orientation,
        };
        let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
        img.apply_orientation(orientation);
        Some(img)
    })?;

    let rgb = decoded.to_rgb8();
    let (width, height) = rgb.dimensions();
    let longest = width.max(height);
    if longest <= ANALYSIS_MAX_EDGE || width == 0 || height == 0 {
        return Some(rgb);
    }
    let scale = ANALYSIS_MAX_EDGE as f64 / longest as f64;
    let dst_w = (width as f64 * scale).round().max(16.0) as u32;
    let dst_h = (height as f64 * scale).round().max(16.0) as u32;
    let source =
        fir::images::Image::from_vec_u8(width, height, rgb.into_raw(), fir::PixelType::U8x3)
            .ok()?;
    let mut target = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x3);
    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
    ANALYSIS_RESIZER
        .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
        .ok()?;
    image::RgbImage::from_raw(dst_w, dst_h, target.into_vec())
}

fn decode_dynamic_image(path: &Path) -> Option<image::DynamicImage> {
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);
    Some(img)
}

fn rgb_to_luma(rgb: &image::RgbImage) -> Vec<f32> {
    rgb.as_raw()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|px| 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
        .collect()
}

fn compute_dhash(rgb: &image::RgbImage) -> u64 {
    let small = image::imageops::resize(rgb, 9, 8, image::imageops::FilterType::Triangle);
    let mut hash = 0_u64;
    for row in 0..8 {
        for column in 0..8 {
            let l_px = small.get_pixel(column, row);
            let r_px = small.get_pixel(column + 1, row);
            let left = 0.299 * l_px[0] as f32 + 0.587 * l_px[1] as f32 + 0.114 * l_px[2] as f32;
            let right = 0.299 * r_px[0] as f32 + 0.587 * r_px[1] as f32 + 0.114 * r_px[2] as f32;
            if left > right {
                hash |= 1 << (row * 8 + column);
            }
        }
    }
    hash
}

/// Computes Laplacian variance & normalized Tenengrad gradient energy inside `[x0..x1, y0..y1]`.
fn region_sharpness_raw(
    luma: &[f32],
    width: usize,
    height: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> (f32, f32) {
    let start_x = x0.max(1);
    let start_y = y0.max(1);
    let end_x = x1.min(width.saturating_sub(1));
    let end_y = y1.min(height.saturating_sub(1));
    if end_x <= start_x || end_y <= start_y {
        return (0.0, 0.0);
    }

    let mut lap_sum = 0.0_f64;
    let mut lap_sq_sum = 0.0_f64;
    let mut grad_sum = 0.0_f64;
    let mut count = 0_usize;

    for y in start_y..end_y {
        let row = y * width;
        let up = (y - 1) * width;
        let down = (y + 1) * width;
        for x in start_x..end_x {
            let center = luma[row + x];
            let left = luma[row + x - 1];
            let right = luma[row + x + 1];
            let top = luma[up + x];
            let bottom = luma[down + x];

            let lap = (4.0 * center - left - right - top - bottom) as f64;
            lap_sum += lap;
            lap_sq_sum += lap * lap;

            let gx = (right - left) as f64;
            let gy = (bottom - top) as f64;
            grad_sum += (gx * gx + gy * gy).sqrt();
            count += 1;
        }
    }

    if count == 0 {
        return (0.0, 0.0);
    }
    let n = count as f64;
    let lap_mean = lap_sum / n;
    let lap_var = (lap_sq_sum / n - lap_mean * lap_mean).max(0.0);
    let mean_grad = grad_sum / n;
    (lap_var as f32, mean_grad as f32)
}

fn sharpness_to_score(lap_var: f32, mean_grad: f32) -> f32 {
    // Log-compressed calibration tuned for <=512px photography frames:
    // Blurry frames have lap_var ~ 5..45 & grad ~ 2..7; crisp focus has lap_var ~ 180..1800 & grad ~ 14..45.
    let lap_score = ((lap_var.max(0.0) + 1.0).ln() - 2.2) / 5.1 * 100.0;
    let grad_score = ((mean_grad.max(0.0) + 1.0).ln() - 1.2) / 2.6 * 100.0;
    (0.65 * lap_score + 0.35 * grad_score).clamp(0.0, 100.0)
}

/// Subject-aware 5x5 patch sharpness: averages the sharpest top patches (favoring center/thirds)
/// so shallow-depth-of-field portraits with creamy bokeh aren't misclassified as blurry.
fn subject_sharpness_score(luma: &[f32], width: usize, height: usize) -> (f32, f32) {
    const GRID: usize = 5;
    if width < 16 || height < 16 {
        return (0.0, 0.0);
    }
    let cell_w = width / GRID;
    let cell_h = height / GRID;
    let mut patch_scores = Vec::with_capacity(GRID * GRID);
    let mut thirds_energy = 0.0_f32;
    let mut border_energy = 0.0_f32;

    for gy in 0..GRID {
        for gx in 0..GRID {
            let x0 = gx * cell_w;
            let y0 = gy * cell_h;
            let x1 = if gx + 1 == GRID {
                width
            } else {
                (gx + 1) * cell_w
            };
            let y1 = if gy + 1 == GRID {
                height
            } else {
                (gy + 1) * cell_h
            };
            let (lap_var, mean_grad) = region_sharpness_raw(luma, width, height, x0, y0, x1, y1);
            let score = sharpness_to_score(lap_var, mean_grad);
            // Slight boost for inner subject region (1..=3) over extreme corners.
            let is_inner = (1..=3).contains(&gx) && (1..=3).contains(&gy);
            let weighted = if is_inner { score * 1.05 } else { score * 0.92 };
            patch_scores.push(weighted.min(100.0));
            if is_inner {
                thirds_energy += mean_grad;
            } else {
                border_energy += mean_grad;
            }
        }
    }

    patch_scores.sort_by(|a, b| b.total_cmp(a));
    let top_count = 5.min(patch_scores.len());
    let subject_sharpness = patch_scores.iter().take(top_count).sum::<f32>() / top_count as f32;
    let subject_focus_ratio = if thirds_energy + border_energy > 1e-3 {
        (thirds_energy / 9.0) / ((thirds_energy / 9.0) + (border_energy / 16.0))
    } else {
        0.5
    };
    (subject_sharpness.clamp(0.0, 100.0), subject_focus_ratio)
}

/// Sharpness of a square window centered on a normalized landmark, or `None` when too small.
fn landmark_sharpness(
    luma: &[f32],
    width: usize,
    height: usize,
    point: (f32, f32),
    half: f32,
) -> Option<f32> {
    let cx = point.0 * width as f32;
    let cy = point.1 * height as f32;
    let x0 = (cx - half).max(0.0).floor() as usize;
    let y0 = (cy - half).max(0.0).floor() as usize;
    let x1 = ((cx + half).ceil() as usize).min(width);
    let y1 = ((cy + half).ceil() as usize).min(height);
    if x1.saturating_sub(x0) < 5 || y1.saturating_sub(y0) < 5 {
        return None;
    }
    let (lap, grad) = region_sharpness_raw(luma, width, height, x0, y0, x1, y1);
    Some(sharpness_to_score(lap, grad))
}

/// Returns the face focus score and, when eye landmarks exist, the sharper (in-focus) eye
/// position so the loupe can jump straight to it.
pub(crate) fn single_face_sharpness_score(
    luma: &[f32],
    width: usize,
    height: usize,
    face: FaceBox,
) -> (Option<f32>, Option<(f32, f32)>) {
    let x0 = (face.x1 * width as f32).floor() as usize;
    let y0 = (face.y1 * height as f32).floor() as usize;
    let x1 = (face.x2 * width as f32).ceil() as usize;
    let y1 = (face.y2 * height as f32).ceil() as usize;
    if x1.saturating_sub(x0) < 10 || y1.saturating_sub(y0) < 10 {
        return (None, None);
    }
    let (face_lap, face_grad) = region_sharpness_raw(luma, width, height, x0, y0, x1, y1);
    let face_score = sharpness_to_score(face_lap, face_grad);

    if let (Some(left), Some(right)) = (face.left_eye, face.right_eye) {
        let eye_dist =
            ((right.0 - left.0) * width as f32).hypot((right.1 - left.1) * height as f32);
        let half = (eye_dist * 0.35).max(4.0);
        let left_score = landmark_sharpness(luma, width, height, left, half);
        let right_score = landmark_sharpness(luma, width, height, right, half);
        let best = match (left_score, right_score) {
            (Some(l), Some(r)) if r > l => Some((r, right)),
            (Some(l), _) => Some((l, left)),
            (None, Some(r)) => Some((r, right)),
            (None, None) => None,
        };
        if let Some((eye_score, eye_point)) = best {
            return (
                Some((0.65 * eye_score + 0.35 * face_score).clamp(0.0, 100.0)),
                Some(eye_point),
            );
        }
    }

    // Weight upper 60% of the face box (eyes/brows) together with full face box.
    let eye_y1 = y0 + ((y1 - y0) as f32 * 0.62).round() as usize;
    let (eye_lap, eye_grad) = region_sharpness_raw(luma, width, height, x0, y0, x1, eye_y1);
    let eye_score = sharpness_to_score(eye_lap, eye_grad);
    (
        Some((0.45 * face_score + 0.55 * eye_score).clamp(0.0, 100.0)),
        None,
    )
}

fn evaluate_faces(
    rgb: &image::RgbImage,
    luma: &[f32],
    width: usize,
    height: usize,
    faces: &[FaceBox],
    models: Option<&LoadedOnnxModels>,
) -> (Vec<FaceFocusMetric>, Option<f32>, bool) {
    if faces.is_empty() {
        return (Vec::new(), None, false);
    }
    let mut ordered = faces.to_vec();
    ordered.sort_by(|a, b| {
        let weight_a = (a.x2 - a.x1) * (a.y2 - a.y1) * a.score;
        let weight_b = (b.x2 - b.x1) * (b.y2 - b.y1) * b.score;
        weight_b.total_cmp(&weight_a)
    });

    let mut metrics = Vec::with_capacity(ordered.len());
    let mut primary_sharpness = None;
    let mut any_blink = false;

    for (index, face) in ordered.into_iter().enumerate() {
        let (sharpness, focus_eye) = single_face_sharpness_score(luma, width, height, face);
        if index == 0 {
            primary_sharpness = sharpness;
        }
        let eye_open_prob = models.and_then(|loaded| loaded.predict_face_eye_open_prob(rgb, face));
        let eyes_closed = eye_open_prob.is_some_and(|prob| prob < 0.38);
        if eyes_closed && index < 3 {
            any_blink = true;
        }
        metrics.push(FaceFocusMetric {
            x1: face.x1,
            y1: face.y1,
            x2: face.x2,
            y2: face.y2,
            sharpness_score: sharpness.unwrap_or(0.0).round().clamp(0.0, 100.0) as u8,
            eyes_closed,
            eye_open_prob,
            eye_x: focus_eye.map(|point| point.0),
            eye_y: focus_eye.map(|point| point.1),
        });
    }
    (metrics, primary_sharpness, any_blink)
}

fn evaluate_exposure_and_color(rgb: &image::RgbImage, luma: &[f32]) -> (f32, Option<String>, f32) {
    if luma.is_empty() {
        return (50.0, None, 50.0);
    }
    let n = luma.len() as f32;
    let mut mean = 0.0_f32;
    let mut clipped_dark = 0_usize;
    let mut clipped_bright = 0_usize;
    for &v in luma {
        mean += v;
        if v < 12.0 {
            clipped_dark += 1;
        } else if v > 245.0 {
            clipped_bright += 1;
        }
    }
    mean /= n;
    let variance = luma.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n;
    let std_dev = variance.sqrt();
    let dark_ratio = clipped_dark as f32 / n;
    let bright_ratio = clipped_bright as f32 / n;

    let exposure_hint = if mean < 34.0 || dark_ratio > 0.42 {
        Some("偏暗".to_string())
    } else if mean > 220.0 || bright_ratio > 0.30 {
        Some("過曝".to_string())
    } else if mean > 202.0 {
        Some("偏亮".to_string())
    } else {
        None
    };

    let mean_penalty = ((mean - 122.0).abs() / 122.0 * 48.0).min(48.0);
    let clip_penalty =
        ((dark_ratio - 0.12).max(0.0) * 90.0 + (bright_ratio - 0.08).max(0.0) * 110.0).min(45.0);
    let contrast_bonus = ((std_dev - 18.0) / 48.0 * 24.0).clamp(0.0, 24.0);
    let exposure_score = (82.0 - mean_penalty - clip_penalty + contrast_bonus).clamp(0.0, 100.0);

    // Measure color richness (mean saturation) so flat hazy/muddy frames rank below vibrant well-toned ones.
    let mut sat_sum = 0.0_f32;
    let pixels = rgb.as_raw().as_chunks::<3>().0;
    for px in pixels.iter().step_by(4) {
        let max_c = px[0].max(px[1]).max(px[2]) as f32;
        let min_c = px[0].min(px[1]).min(px[2]) as f32;
        if max_c > 1.0 {
            sat_sum += (max_c - min_c) / max_c;
        }
    }
    let avg_sat = sat_sum / (pixels.len().div_ceil(4).max(1) as f32);
    let color_score = (60.0 + (avg_sat * 70.0).min(30.0) + (std_dev / 64.0 * 15.0).min(15.0)
        - (avg_sat - 0.72).max(0.0) * 40.0)
        .clamp(0.0, 100.0);

    (exposure_score, exposure_hint, color_score)
}

struct AnalyzedFrame {
    relative_path: String,
    size: u64,
    modified_at: u64,
    hash: u64,
    blur_hint: bool,
    blink_hint: bool,
    exposure_hint: Option<String>,
    eye_hint: Option<String>,
    sharpness_score: u8,
    aesthetic_score: Option<u8>,
    quality_score: u8,
    face_count: u8,
    faces: Vec<FaceFocusMetric>,
    focus_note: Option<String>,
    engine: String,
    model_signature: String,
}

impl From<CachedAssistanceFrame> for AnalyzedFrame {
    fn from(cached: CachedAssistanceFrame) -> Self {
        Self {
            relative_path: cached.relative_path,
            size: cached.size,
            modified_at: cached.modified_at,
            hash: cached.hash,
            blur_hint: cached.blur_hint,
            blink_hint: cached.blink_hint,
            exposure_hint: cached.exposure_hint,
            eye_hint: cached.eye_hint,
            sharpness_score: cached.sharpness_score,
            aesthetic_score: cached.aesthetic_score,
            quality_score: cached.quality_score,
            face_count: cached.face_count,
            faces: cached.faces,
            focus_note: cached.focus_note,
            engine: cached.engine,
            model_signature: cached.model_signature,
        }
    }
}

impl AnalyzedFrame {
    fn to_cached(&self) -> CachedAssistanceFrame {
        CachedAssistanceFrame {
            relative_path: self.relative_path.clone(),
            size: self.size,
            modified_at: self.modified_at,
            engine: self.engine.clone(),
            model_signature: self.model_signature.clone(),
            hash: self.hash,
            blur_hint: self.blur_hint,
            blink_hint: self.blink_hint,
            exposure_hint: self.exposure_hint.clone(),
            eye_hint: self.eye_hint.clone(),
            sharpness_score: self.sharpness_score,
            aesthetic_score: self.aesthetic_score,
            quality_score: self.quality_score,
            face_count: self.face_count,
            faces: self.faces.clone(),
            focus_note: self.focus_note.clone(),
        }
    }
}

fn analyze_single_frame(
    root: &Path,
    relative_path: String,
    size: u64,
    mtime: u64,
    models: Option<&LoadedOnnxModels>,
) -> Option<AnalyzedFrame> {
    let original = library_photo_path(root, &relative_path).ok()?;
    let source = preferred_analysis_source(root, &relative_path, &original);
    let rgb = decode_rgb_for_analysis(&source)?;
    let (width, height) = rgb.dimensions();
    let luma = rgb_to_luma(&rgb);
    let hash = compute_dhash(&rgb);

    let (subject_sharpness, focus_ratio) =
        subject_sharpness_score(&luma, width as usize, height as usize);
    let (exposure_score, exposure_hint, color_score) = evaluate_exposure_and_color(&rgb, &luma);
    let composition_score =
        (0.55 * color_score + 0.45 * (focus_ratio * 100.0).clamp(20.0, 95.0)).clamp(0.0, 100.0);

    let detected_faces = models
        .map(|loaded| loaded.detect_faces(&rgb))
        .unwrap_or_default();
    let (faces, face_sharpness, blink_hint) = evaluate_faces(
        &rgb,
        &luma,
        width as usize,
        height as usize,
        &detected_faces,
        models,
    );
    let face_count = faces.len().min(u8::MAX as usize) as u8;

    let aesthetic_score = models.and_then(|loaded| loaded.predict_aesthetic_score(&rgb));

    let effective_sharpness = match face_sharpness {
        Some(face_s) => 0.70 * face_s + 0.30 * subject_sharpness,
        None => subject_sharpness,
    };

    let face_blurry = face_sharpness.is_some_and(|score| score < 30.0);
    let blur_hint = face_blurry || effective_sharpness < 32.0;

    let mut composite = if let Some(aesthetic) = aesthetic_score {
        0.40 * effective_sharpness
            + 0.35 * aesthetic as f32
            + 0.15 * exposure_score
            + 0.10 * composition_score
    } else {
        0.52 * effective_sharpness + 0.24 * exposure_score + 0.24 * composition_score
    };
    if blur_hint {
        composite = (composite * 0.68).min(48.0);
    }
    if blink_hint {
        composite = (composite * 0.72).min(54.0);
    }
    let eyes_confirmed_open =
        !faces.is_empty() && !blink_hint && faces.iter().any(|face| face.eye_open_prob.is_some());
    if face_sharpness.is_some_and(|score| score >= 58.0) && !blur_hint && !blink_hint {
        composite = (composite + if eyes_confirmed_open { 7.0 } else { 5.0 }).min(100.0);
    }

    let focus_note = if blink_hint {
        Some("疑似閉眼".into())
    } else if face_blurry {
        Some("人像主體失焦".into())
    } else if face_sharpness.is_some_and(|score| score >= 58.0) {
        Some(
            if eyes_confirmed_open {
                "人像清晰 · 睜眼"
            } else {
                "人像對焦清晰"
            }
            .into(),
        )
    } else if blur_hint {
        Some("疑似失焦或手震".into())
    } else {
        None
    };

    let eye_hint = if blink_hint {
        Some("疑似閉眼".into())
    } else if face_blurry {
        Some("臉部區域偏模糊".into())
    } else {
        None
    };

    let engine = models
        .map(|loaded| loaded.engine_id.clone())
        .unwrap_or_else(|| "local-vision".into());
    let model_signature = models
        .map(|loaded| loaded.model_signature.clone())
        .unwrap_or_else(|| "v1:local-vision".into());

    Some(AnalyzedFrame {
        relative_path,
        size,
        modified_at: mtime,
        hash,
        blur_hint,
        blink_hint,
        exposure_hint,
        eye_hint,
        sharpness_score: effective_sharpness.round().clamp(0.0, 100.0) as u8,
        aesthetic_score,
        quality_score: composite.round().clamp(0.0, 100.0) as u8,
        face_count,
        faces,
        focus_note,
        engine,
        model_signature,
    })
}

struct SimilarityNode {
    hash: u64,
    paths: Vec<String>,
    children: HashMap<u32, usize>,
}

pub struct SimilarityIndex {
    nodes: Vec<SimilarityNode>,
    root: Option<usize>,
}

impl SimilarityIndex {
    #[cfg(test)]
    pub fn from_entries(entries: &[(String, (u64, f32, f32))]) -> Self {
        let mut index = Self {
            nodes: Vec::new(),
            root: None,
        };
        for (path, (hash, _, _)) in entries {
            index.insert(path.clone(), *hash);
        }
        index
    }

    fn from_hashes(entries: &[(String, u64)]) -> Self {
        let mut index = Self {
            nodes: Vec::new(),
            root: None,
        };
        for (path, hash) in entries {
            index.insert(path.clone(), *hash);
        }
        index
    }

    fn insert(&mut self, path: String, hash: u64) {
        let Some(mut node_index) = self.root else {
            self.nodes.push(SimilarityNode {
                hash,
                paths: vec![path],
                children: HashMap::new(),
            });
            self.root = Some(0);
            return;
        };
        loop {
            let node = &mut self.nodes[node_index];
            let distance = (node.hash ^ hash).count_ones();
            if distance == 0 {
                node.paths.push(path);
                return;
            }
            if let Some(next) = node.children.get(&distance) {
                node_index = *next;
                continue;
            }
            let next = self.nodes.len();
            self.nodes.push(SimilarityNode {
                hash,
                paths: vec![path],
                children: HashMap::new(),
            });
            self.nodes[node_index].children.insert(distance, next);
            return;
        }
    }

    #[cfg(test)]
    pub fn similar_path(&self, target_path: &str, target_hash: u64) -> Option<String> {
        self.similar_paths(target_path, target_hash, 7)
            .into_iter()
            .next()
    }

    fn similar_paths(&self, target_path: &str, target_hash: u64, max_distance: u32) -> Vec<String> {
        let mut matches = Vec::new();
        let mut pending = self.root.into_iter().collect::<Vec<_>>();
        while let Some(node_index) = pending.pop() {
            let node = &self.nodes[node_index];
            let distance = (node.hash ^ target_hash).count_ones();
            if distance <= max_distance {
                for path in &node.paths {
                    if path.as_str() != target_path {
                        matches.push(path.clone());
                    }
                }
            }
            let minimum = distance.saturating_sub(max_distance);
            let maximum = distance + max_distance;
            pending.extend(node.children.iter().filter_map(|(edge, child)| {
                (*edge >= minimum && *edge <= maximum).then_some(*child)
            }));
        }
        matches
    }
}

fn find_root(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}

fn union_sets(parent: &mut [usize], a: usize, b: usize) {
    let ra = find_root(parent, a);
    let rb = find_root(parent, b);
    if ra != rb {
        parent[rb] = ra;
    }
}

fn finalize_assistance_results(frames: Vec<AnalyzedFrame>) -> Vec<AssistanceResult> {
    let hash_entries = frames
        .iter()
        .map(|frame| (frame.relative_path.clone(), frame.hash))
        .collect::<Vec<_>>();
    let similarity_index = SimilarityIndex::from_hashes(&hash_entries);
    let index_by_path = frames
        .iter()
        .enumerate()
        .map(|(index, frame)| (frame.relative_path.clone(), index))
        .collect::<HashMap<_, _>>();

    // Cluster similar frames via union-find so each similar group nominates its best photo.
    let mut parent = (0..frames.len()).collect::<Vec<_>>();
    let mut first_similar = vec![None; frames.len()];
    for (index, frame) in frames.iter().enumerate() {
        let mut neighbors = similarity_index.similar_paths(&frame.relative_path, frame.hash, 7);
        neighbors.sort();
        first_similar[index] = neighbors.first().cloned();
        for neighbor in neighbors {
            if let Some(&other_index) = index_by_path.get(&neighbor) {
                union_sets(&mut parent, index, other_index);
            }
        }
    }

    let mut clusters = HashMap::<usize, Vec<usize>>::new();
    for index in 0..frames.len() {
        let root = find_root(&mut parent, index);
        clusters.entry(root).or_default().push(index);
    }

    let mut best_indices = HashSet::new();
    let mut standalone_indices = Vec::new();
    for members in clusters.values() {
        if members.len() >= 2 {
            if let Some(&winner) = members
                .iter()
                .filter(|&&idx| !frames[idx].blur_hint && !frames[idx].blink_hint)
                .max_by_key(|&&idx| (frames[idx].quality_score, frames[idx].sharpness_score))
                .or_else(|| {
                    members
                        .iter()
                        .filter(|&&idx| !frames[idx].blur_hint)
                        .max_by_key(|&&idx| {
                            (frames[idx].quality_score, frames[idx].sharpness_score)
                        })
                })
            {
                best_indices.insert(winner);
            }
        } else if let Some(&idx) = members.first() {
            standalone_indices.push(idx);
        }
    }

    // Recommend standout standalone shots (non-blurry, non-blink, high quality, top 20% of standalone frames).
    let mut standalone_ranked = standalone_indices
        .into_iter()
        .filter(|&idx| {
            !frames[idx].blur_hint && !frames[idx].blink_hint && frames[idx].quality_score >= 74
        })
        .collect::<Vec<_>>();
    standalone_ranked.sort_by(|&a, &b| {
        (frames[b].quality_score, frames[b].sharpness_score)
            .cmp(&(frames[a].quality_score, frames[a].sharpness_score))
    });
    let standout_cap = (frames.len() / 5).max(1);
    for idx in standalone_ranked.into_iter().take(standout_cap) {
        best_indices.insert(idx);
    }

    let mut result = Vec::with_capacity(frames.len());
    for (index, frame) in frames.into_iter().enumerate() {
        let recommended_best = best_indices.contains(&index);
        let similar_group = first_similar[index]
            .as_ref()
            .map(|other_path| format!("相似：{other_path}"));
        let mut notes = Vec::new();
        if recommended_best {
            if similar_group.is_some() {
                notes.push("同組最佳".to_string());
            } else {
                notes.push("畫質出色".to_string());
            }
        }
        if let Some(focus) = frame.focus_note {
            notes.push(focus);
        }
        let summary = (!notes.is_empty()).then(|| notes.join(" · "));

        result.push(AssistanceResult {
            relative_path: frame.relative_path,
            blur_hint: frame.blur_hint,
            blink_hint: frame.blink_hint,
            exposure_hint: frame.exposure_hint,
            similar_group,
            eye_hint: frame.eye_hint,
            sharpness_score: frame.sharpness_score,
            aesthetic_score: frame.aesthetic_score,
            quality_score: frame.quality_score,
            face_count: frame.face_count,
            faces: frame.faces,
            recommended_best,
            summary,
            engine: frame.engine,
        });
    }
    result
}

pub fn load_cached_library_assistance(
    root_path: &Path,
    db: &DbState,
    ai_state: Option<&AiState>,
    tier: AiTier,
) -> Result<Vec<AssistanceResult>, String> {
    let expected_signature = ai_state
        .map(|state| state.model_signature(tier))
        .unwrap_or_else(|| "v1:local-vision".into());
    let (cached_map, indexed_photos) = db.with_manifest(root_path, |connection, _| {
        Ok((
            read_ai_assistance_cache(connection)?,
            read_indexed_photos(connection)?,
        ))
    })?;
    if cached_map.is_empty() {
        return Ok(Vec::new());
    }
    let mut frames = Vec::new();
    for (relative_path, cached) in cached_map {
        if cached.model_signature != expected_signature {
            continue;
        }
        let matches_photo = indexed_photos.get(&relative_path).is_some_and(|photo| {
            photo.size == cached.size && photo.modified_at == cached.modified_at
        });
        if matches_photo {
            frames.push(AnalyzedFrame::from(cached));
        }
    }
    if frames.is_empty() {
        return Ok(Vec::new());
    }
    frames.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    Ok(finalize_assistance_results(frames))
}

pub fn analyze_library_assistance(
    root_path: &Path,
    relative_paths: Vec<String>,
    ai_state: Option<&AiState>,
    tier: AiTier,
    db: Option<&DbState>,
    app: Option<&tauri::AppHandle>,
) -> Result<Vec<AssistanceResult>, String> {
    let paths = unique_library_paths(root_path, relative_paths)?;
    let total = paths.len();
    let root_display = root_path.to_string_lossy().into_owned();
    let loaded_models = ai_state.and_then(|state| state.load_models(tier));
    let engine_id = loaded_models
        .as_ref()
        .map(|models| models.engine_id.clone())
        .unwrap_or_else(|| "local-vision".into());
    let model_signature = loaded_models
        .as_ref()
        .map(|models| models.model_signature.clone())
        .unwrap_or_else(|| "v1:local-vision".into());

    let cached_map = db
        .and_then(|state| {
            state
                .with_manifest(root_path, |connection, _| {
                    read_ai_assistance_cache(connection)
                })
                .ok()
        })
        .unwrap_or_default();

    let mut cached_frames = Vec::new();
    let mut pending_paths: Vec<(String, u64, u64)> = Vec::new();
    for relative_path in paths {
        let Ok(photo_path) = library_photo_path(root_path, &relative_path) else {
            continue;
        };
        let Ok(metadata) = fs::metadata(&photo_path) else {
            continue;
        };
        let size = metadata.len();
        let mtime = modified_at(&metadata);
        if let Some(cached) = cached_map.get(&relative_path) {
            if cached.size == size
                && cached.modified_at == mtime
                && cached.engine == engine_id
                && cached.model_signature == model_signature
            {
                cached_frames.push(AnalyzedFrame::from(cached.clone()));
                continue;
            }
        }
        pending_paths.push((relative_path, size, mtime));
    }

    let initial_processed = cached_frames.len();
    if let Some(app_handle) = app {
        let _ = app_handle.emit(
            "cadris://ai-analysis-progress",
            AiAnalysisProgress {
                root: root_display.clone(),
                processed: initial_processed.min(total),
                total,
                engine: engine_id.clone(),
                done: total == 0 || pending_paths.is_empty(),
            },
        );
    }

    let processed = Arc::new(AtomicUsize::new(initial_processed));
    let last_emit = Arc::new(Mutex::new(Instant::now()));

    let new_frames = if pending_paths.is_empty() {
        Vec::new()
    } else {
        AI_POOL.install(|| {
            pending_paths
                .into_par_iter()
                .filter_map(|(relative_path, size, mtime)| {
                    let analyzed = analyze_single_frame(
                        root_path,
                        relative_path,
                        size,
                        mtime,
                        loaded_models.as_deref(),
                    );
                    let done_count = processed.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Some(app_handle) = app {
                        let should_emit = done_count >= total
                            || last_emit
                                .try_lock()
                                .map(|mut ts| {
                                    if ts.elapsed() >= Duration::from_millis(100) {
                                        *ts = Instant::now();
                                        true
                                    } else {
                                        false
                                    }
                                })
                                .unwrap_or(false);
                        if should_emit {
                            let _ = app_handle.emit(
                                "cadris://ai-analysis-progress",
                                AiAnalysisProgress {
                                    root: root_display.clone(),
                                    processed: done_count.min(total),
                                    total,
                                    engine: engine_id.clone(),
                                    done: false,
                                },
                            );
                        }
                    }
                    analyzed
                })
                .collect::<Vec<_>>()
        })
    };

    if let Some(db_state) = db {
        if !new_frames.is_empty() {
            let entries = new_frames
                .iter()
                .map(AnalyzedFrame::to_cached)
                .collect::<Vec<_>>();
            let _ = db_state.with_manifest(root_path, |connection, _| {
                upsert_ai_assistance_cache(connection, &entries)
            });
        }
    }

    let mut frames = Vec::with_capacity(cached_frames.len() + new_frames.len());
    frames.extend(cached_frames);
    frames.extend(new_frames);
    frames.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

    let result = finalize_assistance_results(frames);

    if let Some(app_handle) = app {
        let _ = app_handle.emit(
            "cadris://ai-analysis-progress",
            AiAnalysisProgress {
                root: root_display,
                processed: total,
                total,
                engine: engine_id,
                done: true,
            },
        );
    }

    Ok(result)
}
