use crate::{
    core::{
        ai::{AiState, AiTier, FaceBox, LoadedOnnxModels},
        db::{
            load_face_embeddings, read_ai_assistance_cache, read_indexed_photos,
            semantic_file_versions, upsert_ai_assistance_cache, upsert_face_embeddings,
            upsert_semantic_embeddings, CachedAssistanceFrame, CachedFaceEmbedding,
            CachedSemanticEmbedding, DbState,
        },
        faces::{
            align_face_112, embed_face_112, enrich_assistance_with_people, FaceIdState,
            FACE_EMBEDDING_DIM, FACE_ID_MODEL_SIGNATURE,
        },
        paths::{library_photo_path, modified_at, unique_library_paths, worker_count},
        semantic::{
            preprocess_siglip2_image, LoadedSemanticModels, SemanticState,
            SEMANTIC_MODEL_SIGNATURE, SIGLIP2_EMBEDDING_DIM,
        },
        thumbnails::{
            extract_embedded_jpeg_preview, read_raw_exif_orientation, thumbnail_path,
            valid_thumbnail_cache,
        },
    },
    models::{
        AiAnalysisProgress, AssistanceResult, FaceFocusMetric, SemanticIndexProgress,
        ThumbnailVariant,
    },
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
    sync::{mpsc, Arc, LazyLock},
    time::{Duration, Instant},
};
use tauri::Emitter;

const ANALYSIS_MAX_EDGE: u32 = 512;
const AI_BATCH_SIZE: usize = 8;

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
    let (_permit, decoded) = decode_dynamic_image(path).or_else(|| {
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
        crate::core::image_budget::decode(decoder, orientation)
    })?;

    let rgb = decoded.into_rgb8();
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

fn decode_dynamic_image(
    path: &Path,
) -> Option<(
    crate::core::image_budget::ImagePermit<'static>,
    image::DynamicImage,
)> {
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    crate::core::image_budget::decode(decoder, orientation)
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
) -> (Vec<FaceFocusMetric>, Option<f32>, bool, Vec<FaceBox>) {
    if faces.is_empty() {
        return (Vec::new(), None, false, Vec::new());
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

    for (index, &face) in ordered.iter().enumerate() {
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
            person_id: None,
            person_name: None,
            is_vip: false,
        });
    }
    (metrics, primary_sharpness, any_blink, ordered)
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

struct PreparedAssistanceFrame {
    relative_path: String,
    size: u64,
    mtime: u64,
    hash: u64,
    exposure_score: f32,
    exposure_hint: Option<String>,
    composition_score: f32,
    subject_sharpness: f32,
    face_sharpness: Option<f32>,
    blink_hint: bool,
    faces: Vec<FaceFocusMetric>,
    aesthetic_input: Option<Vec<f32>>,
}

struct PreparedWorkItem {
    relative_path: String,
    size: u64,
    mtime: u64,
    assistance: Option<PreparedAssistanceFrame>,
    semantic_tensor: Option<Vec<f32>>,
    face_embeddings: Vec<CachedFaceEmbedding>,
}

#[allow(clippy::too_many_arguments)]
fn prepare_work_item(
    root: &Path,
    relative_path: String,
    size: u64,
    mtime: u64,
    need_assistance: bool,
    need_semantic: bool,
    models: Option<&LoadedOnnxModels>,
    face_id_session: Option<&std::sync::Mutex<ort::session::Session>>,
) -> PreparedWorkItem {
    let decoded_rgb = library_photo_path(root, &relative_path)
        .ok()
        .map(|original| preferred_analysis_source(root, &relative_path, &original))
        .and_then(|source| decode_rgb_for_analysis(&source));

    let Some(rgb) = decoded_rgb else {
        return PreparedWorkItem {
            relative_path,
            size,
            mtime,
            assistance: None,
            semantic_tensor: None,
            face_embeddings: Vec::new(),
        };
    };

    let semantic_tensor = if need_semantic {
        preprocess_siglip2_image(&rgb).ok()
    } else {
        None
    };

    let mut face_embeddings = Vec::new();
    let assistance = if need_assistance {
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
        let (faces, face_sharpness, blink_hint, ordered_boxes) = evaluate_faces(
            &rgb,
            &luma,
            width as usize,
            height as usize,
            &detected_faces,
            models,
        );
        if let Some(face_session) = face_id_session {
            for (face_index, face_box) in ordered_boxes.iter().enumerate() {
                let chip = align_face_112(&rgb, face_box);
                if let Some(embedding) = embed_face_112(face_session, &chip) {
                    face_embeddings.push(CachedFaceEmbedding {
                        relative_path: relative_path.clone(),
                        face_index,
                        size,
                        modified_at: mtime,
                        model_signature: FACE_ID_MODEL_SIGNATURE.into(),
                        x1: face_box.x1,
                        y1: face_box.y1,
                        x2: face_box.x2,
                        y2: face_box.y2,
                        embedding,
                        person_id: None,
                    });
                }
            }
        }
        let aesthetic_input = models.and_then(|loaded| loaded.prepare_aesthetic_input(&rgb));

        Some(PreparedAssistanceFrame {
            relative_path: relative_path.clone(),
            size,
            mtime,
            hash,
            exposure_score,
            exposure_hint,
            composition_score,
            subject_sharpness,
            face_sharpness,
            blink_hint,
            faces,
            aesthetic_input,
        })
    } else {
        None
    };

    PreparedWorkItem {
        relative_path,
        size,
        mtime,
        assistance,
        semantic_tensor,
        face_embeddings,
    }
}

fn finalize_prepared_frame(
    frame: PreparedAssistanceFrame,
    aesthetic_score: Option<u8>,
    models: Option<&LoadedOnnxModels>,
) -> AnalyzedFrame {
    let face_count = frame.faces.len().min(u8::MAX as usize) as u8;
    let effective_sharpness = match frame.face_sharpness {
        Some(face_s) => 0.70 * face_s + 0.30 * frame.subject_sharpness,
        None => frame.subject_sharpness,
    };

    let face_blurry = frame.face_sharpness.is_some_and(|score| score < 30.0);
    let blur_hint = face_blurry || effective_sharpness < 32.0;

    let mut composite = if let Some(aesthetic) = aesthetic_score {
        0.40 * effective_sharpness
            + 0.35 * aesthetic as f32
            + 0.15 * frame.exposure_score
            + 0.10 * frame.composition_score
    } else {
        0.52 * effective_sharpness + 0.24 * frame.exposure_score + 0.24 * frame.composition_score
    };
    if blur_hint {
        composite = (composite * 0.68).min(48.0);
    }
    if frame.blink_hint {
        composite = (composite * 0.72).min(54.0);
    }
    let eyes_confirmed_open = !frame.faces.is_empty()
        && !frame.blink_hint
        && frame.faces.iter().any(|face| face.eye_open_prob.is_some());
    if frame.face_sharpness.is_some_and(|score| score >= 58.0) && !blur_hint && !frame.blink_hint {
        composite = (composite + if eyes_confirmed_open { 7.0 } else { 5.0 }).min(100.0);
    }

    let focus_note = if frame.blink_hint {
        Some("疑似閉眼".into())
    } else if face_blurry {
        Some("人像主體失焦".into())
    } else if frame.face_sharpness.is_some_and(|score| score >= 58.0) {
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

    let eye_hint = if frame.blink_hint {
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

    AnalyzedFrame {
        relative_path: frame.relative_path,
        size: frame.size,
        modified_at: frame.mtime,
        hash: frame.hash,
        blur_hint,
        blink_hint: frame.blink_hint,
        exposure_hint: frame.exposure_hint,
        eye_hint,
        sharpness_score: effective_sharpness.round().clamp(0.0, 100.0) as u8,
        aesthetic_score,
        quality_score: composite.round().clamp(0.0, 100.0) as u8,
        face_count,
        faces: frame.faces,
        focus_note,
        engine,
        model_signature,
    }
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
            failed_cache_writes: 0,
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
    let mut results = finalize_assistance_results(frames);
    let _ = db.with_manifest(root_path, |connection, _| {
        enrich_assistance_with_people(connection, &mut results)
    });
    Ok(results)
}

/// Extracts missing face embeddings for photos already in `ai_assistance_cache` that have faces,
/// allowing users who download the Face ID model after AI analysis to cluster immediately.
pub fn ensure_face_embeddings_for_library(
    root_path: &Path,
    db: &DbState,
    ai_state: Option<&AiState>,
    tier: AiTier,
    face_id_state: &FaceIdState,
) -> Result<usize, String> {
    let Some(face_session) = face_id_state.loaded_session()? else {
        return Err("尚未安裝人物辨識模型，請先至設定頁下載".into());
    };
    let (cached_map, existing_embeddings) = db.with_manifest(root_path, |connection, _| {
        Ok((
            read_ai_assistance_cache(connection)?,
            load_face_embeddings(connection, FACE_ID_MODEL_SIGNATURE, FACE_EMBEDDING_DIM)?,
        ))
    })?;
    let mut existing_by_path: HashMap<String, (u64, u64)> = HashMap::new();
    for entry in existing_embeddings {
        existing_by_path.insert(entry.relative_path, (entry.size, entry.modified_at));
    }

    let targets: Vec<CachedAssistanceFrame> = cached_map
        .into_values()
        .filter(|frame| {
            !frame.faces.is_empty()
                && existing_by_path.get(&frame.relative_path)
                    != Some(&(frame.size, frame.modified_at))
        })
        .collect();
    if targets.is_empty() {
        return Ok(0);
    }

    let loaded_ai = ai_state.and_then(|state| state.load_models(tier));
    let newly_embedded: Vec<CachedFaceEmbedding> = AI_POOL.install(|| {
        targets
            .into_par_iter()
            .flat_map(|frame| {
                let Some(original) = library_photo_path(root_path, &frame.relative_path).ok()
                else {
                    return Vec::new();
                };
                let source = preferred_analysis_source(root_path, &frame.relative_path, &original);
                let Some(rgb) = decode_rgb_for_analysis(&source) else {
                    return Vec::new();
                };
                // Prefer fresh SCRFD 5-point landmarks when Pro face detector is available;
                // otherwise reuse the cached face boxes from ai_assistance_cache.
                let boxes: Vec<FaceBox> = if let Some(ai_models) = loaded_ai.as_deref() {
                    let mut detected = ai_models.detect_faces(&rgb);
                    detected.sort_by(|a, b| {
                        let wa = (a.x2 - a.x1) * (a.y2 - a.y1) * a.score;
                        let wb = (b.x2 - b.x1) * (b.y2 - b.y1) * b.score;
                        wb.total_cmp(&wa)
                    });
                    if detected.is_empty() {
                        frame
                            .faces
                            .iter()
                            .map(|f| FaceBox {
                                x1: f.x1,
                                y1: f.y1,
                                x2: f.x2,
                                y2: f.y2,
                                score: 1.0,
                                left_eye: None,
                                right_eye: None,
                                landmarks: None,
                            })
                            .collect()
                    } else {
                        detected
                    }
                } else {
                    frame
                        .faces
                        .iter()
                        .map(|f| FaceBox {
                            x1: f.x1,
                            y1: f.y1,
                            x2: f.x2,
                            y2: f.y2,
                            score: 1.0,
                            left_eye: None,
                            right_eye: None,
                            landmarks: None,
                        })
                        .collect()
                };

                let mut out = Vec::new();
                for (face_index, face_box) in boxes.iter().enumerate() {
                    let chip = align_face_112(&rgb, face_box);
                    if let Some(embedding) = embed_face_112(&face_session, &chip) {
                        out.push(CachedFaceEmbedding {
                            relative_path: frame.relative_path.clone(),
                            face_index,
                            size: frame.size,
                            modified_at: frame.modified_at,
                            model_signature: FACE_ID_MODEL_SIGNATURE.into(),
                            x1: face_box.x1,
                            y1: face_box.y1,
                            x2: face_box.x2,
                            y2: face_box.y2,
                            embedding,
                            person_id: None,
                        });
                    }
                }
                out
            })
            .collect()
    });
    let count = newly_embedded.len();
    if !newly_embedded.is_empty() {
        db.with_manifest(root_path, |connection, _| {
            upsert_face_embeddings(connection, &newly_embedded)
        })?;
    }
    Ok(count)
}

#[cfg(test)]
pub fn analyze_library_assistance(
    root_path: &Path,
    relative_paths: Vec<String>,
    ai_state: Option<&AiState>,
    tier: AiTier,
    db: Option<&DbState>,
    app: Option<&tauri::AppHandle>,
) -> Result<Vec<AssistanceResult>, String> {
    analyze_library_assistance_with_semantic(
        root_path,
        relative_paths,
        ai_state,
        tier,
        None,
        false,
        None,
        db,
        app,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn analyze_library_assistance_with_semantic(
    root_path: &Path,
    relative_paths: Vec<String>,
    ai_state: Option<&AiState>,
    tier: AiTier,
    semantic_state: Option<&SemanticState>,
    include_semantic: bool,
    face_id_state: Option<&FaceIdState>,
    db: Option<&DbState>,
    app: Option<&tauri::AppHandle>,
) -> Result<Vec<AssistanceResult>, String> {
    let paths = unique_library_paths(root_path, relative_paths)?;
    let total = paths.len();
    let root_display = root_path.to_string_lossy().into_owned();
    let loaded_models = ai_state.and_then(|state| state.load_models(tier));
    let semantic_models: Option<Arc<LoadedSemanticModels>> = if include_semantic {
        semantic_state.and_then(SemanticState::load_models_if_installed)
    } else {
        None
    };
    let face_id_session = face_id_state.and_then(|state| state.loaded_session().ok().flatten());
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

    let existing_semantics = if semantic_models.is_some() {
        db.and_then(|state| {
            state
                .with_manifest(root_path, |connection, _| {
                    semantic_file_versions(
                        connection,
                        SEMANTIC_MODEL_SIGNATURE,
                        SIGLIP2_EMBEDDING_DIM,
                    )
                })
                .ok()
        })
        .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let mut cached_frames = Vec::new();
    let mut pending_items: Vec<(String, u64, u64, bool, bool)> = Vec::new();
    let mut semantic_valid_count = 0_usize;

    for relative_path in paths {
        let Ok(photo_path) = library_photo_path(root_path, &relative_path) else {
            continue;
        };
        let Ok(metadata) = fs::metadata(&photo_path) else {
            continue;
        };
        let size = metadata.len();
        let mtime = modified_at(&metadata);
        let assistance_cached = cached_map.get(&relative_path).filter(|cached| {
            cached.size == size
                && cached.modified_at == mtime
                && cached.engine == engine_id
                && cached.model_signature == model_signature
        });
        let need_assistance = assistance_cached.is_none();
        if let Some(cached) = assistance_cached {
            cached_frames.push(AnalyzedFrame::from(cached.clone()));
        }

        let need_semantic = if semantic_models.is_some() {
            if existing_semantics.get(&relative_path) == Some(&(size, mtime)) {
                semantic_valid_count += 1;
                false
            } else {
                true
            }
        } else {
            false
        };

        if need_assistance || need_semantic {
            pending_items.push((relative_path, size, mtime, need_assistance, need_semantic));
        }
    }

    let initial_processed = total.saturating_sub(pending_items.len());
    if let Some(app_handle) = app {
        let _ = app_handle.emit(
            "cadris://ai-analysis-progress",
            AiAnalysisProgress {
                root: root_display.clone(),
                processed: initial_processed.min(total),
                total,
                engine: engine_id.clone(),
                done: total == 0 || pending_items.is_empty(),
            },
        );
        if semantic_models.is_some() && !pending_items.is_empty() {
            let _ = app_handle.emit(
                "cadris://semantic-index-progress",
                SemanticIndexProgress {
                    root: root_display.clone(),
                    processed: semantic_valid_count.min(total),
                    total,
                    indexed: semantic_valid_count,
                    done: false,
                },
            );
        }
    }

    let mut new_frames = Vec::new();
    let mut failed_cache_writes = 0usize;
    let mut newly_computed_semantics = 0_usize;

    if !pending_items.is_empty() {
        let (tx, rx) = mpsc::sync_channel::<PreparedWorkItem>(AI_BATCH_SIZE * 2);
        let root_owned = root_path.to_path_buf();
        let producer_models = loaded_models.clone();
        let producer_face_session = face_id_session;

        let producer = std::thread::spawn(move || {
            AI_POOL.install(|| {
                pending_items.into_par_iter().for_each_with(
                    tx,
                    |sender, (relative_path, size, mtime, need_assistance, need_semantic)| {
                        let item = prepare_work_item(
                            &root_owned,
                            relative_path,
                            size,
                            mtime,
                            need_assistance,
                            need_semantic,
                            producer_models.as_deref(),
                            producer_face_session.as_deref(),
                        );
                        let _ = sender.send(item);
                    },
                );
            });
        });

        let mut processed = initial_processed;
        let mut batch_buffer: Vec<PreparedWorkItem> = Vec::with_capacity(AI_BATCH_SIZE);
        let mut pending_db_assistance: Vec<CachedAssistanceFrame> = Vec::with_capacity(24);
        let mut pending_db_semantic: Vec<CachedSemanticEmbedding> = Vec::with_capacity(24);
        let mut pending_db_faces: Vec<CachedFaceEmbedding> = Vec::with_capacity(32);
        let mut last_emit = Instant::now();

        let flush_batch = |batch: &mut Vec<PreparedWorkItem>,
                           new_frames: &mut Vec<AnalyzedFrame>,
                           pending_db_assistance: &mut Vec<CachedAssistanceFrame>,
                           pending_db_semantic: &mut Vec<CachedSemanticEmbedding>,
                           pending_db_faces: &mut Vec<CachedFaceEmbedding>,
                           newly_computed_semantics: &mut usize,
                           semantic_valid_count: &mut usize| {
            if batch.is_empty() {
                return;
            }
            let items = std::mem::take(batch);

            // 1) Batched aesthetic inference for all items requiring quality analysis.
            let mut assist_frames: Vec<PreparedAssistanceFrame> = Vec::new();
            let mut aesthetic_inputs: Vec<Option<Vec<f32>>> = Vec::new();
            let mut semantic_meta: Vec<(String, u64, u64)> = Vec::new();
            let mut semantic_tensors: Vec<Vec<f32>> = Vec::new();

            for item in items {
                if !item.face_embeddings.is_empty() {
                    pending_db_faces.extend(item.face_embeddings);
                }
                if let Some(mut assist) = item.assistance {
                    aesthetic_inputs.push(assist.aesthetic_input.take());
                    assist_frames.push(assist);
                }
                if let Some(tensor) = item.semantic_tensor {
                    semantic_meta.push((item.relative_path, item.size, item.mtime));
                    semantic_tensors.push(tensor);
                }
            }

            if !assist_frames.is_empty() {
                let scores = match loaded_models.as_deref() {
                    Some(models) => models.predict_aesthetic_scores_from_inputs(&aesthetic_inputs),
                    None => vec![None; assist_frames.len()],
                };
                for (prepared, aesthetic_score) in assist_frames.into_iter().zip(scores) {
                    let analyzed = finalize_prepared_frame(
                        prepared,
                        aesthetic_score,
                        loaded_models.as_deref(),
                    );
                    pending_db_assistance.push(analyzed.to_cached());
                    new_frames.push(analyzed);
                }
            }

            // 2) Batched SigLIP 2 visual inference on the SAME decoded pixels (zero double-decode!).
            if !semantic_tensors.is_empty() {
                if let Some(sem_models) = semantic_models.as_deref() {
                    let embeddings = match sem_models.embed_preprocessed_batch(&semantic_tensors) {
                        Ok(vectors) => vectors,
                        Err(_) => {
                            let mut out = Vec::with_capacity(semantic_tensors.len());
                            for tensor in &semantic_tensors {
                                if let Ok(mut single) = sem_models
                                    .embed_preprocessed_batch(std::slice::from_ref(tensor))
                                {
                                    if let Some(vec) = single.pop() {
                                        out.push(vec);
                                    }
                                }
                            }
                            out
                        }
                    };
                    if embeddings.len() == semantic_meta.len() {
                        for ((relative_path, size, mtime), embedding) in
                            semantic_meta.into_iter().zip(embeddings)
                        {
                            pending_db_semantic.push(CachedSemanticEmbedding {
                                relative_path,
                                size,
                                modified_at: mtime,
                                model_signature: SEMANTIC_MODEL_SIGNATURE.into(),
                                embedding,
                            });
                            *newly_computed_semantics += 1;
                            *semantic_valid_count += 1;
                        }
                    }
                }
            }
        };

        for item in rx {
            processed += 1;
            batch_buffer.push(item);
            if batch_buffer.len() >= AI_BATCH_SIZE {
                flush_batch(
                    &mut batch_buffer,
                    &mut new_frames,
                    &mut pending_db_assistance,
                    &mut pending_db_semantic,
                    &mut pending_db_faces,
                    &mut newly_computed_semantics,
                    &mut semantic_valid_count,
                );
            }

            if let Some(db_state) = db {
                if pending_db_assistance.len() >= 24 {
                    let entries = std::mem::take(&mut pending_db_assistance);
                    if db_state
                        .with_manifest(root_path, |connection, _| {
                            upsert_ai_assistance_cache(connection, &entries)
                        })
                        .is_err()
                    {
                        failed_cache_writes += entries.len();
                    }
                }
                if pending_db_semantic.len() >= 24 {
                    let entries = std::mem::take(&mut pending_db_semantic);
                    if db_state
                        .with_manifest(root_path, |connection, _| {
                            upsert_semantic_embeddings(connection, &entries)
                        })
                        .is_err()
                    {
                        failed_cache_writes += entries.len();
                    }
                }
                if pending_db_faces.len() >= 32 {
                    let entries = std::mem::take(&mut pending_db_faces);
                    if db_state
                        .with_manifest(root_path, |connection, _| {
                            upsert_face_embeddings(connection, &entries)
                        })
                        .is_err()
                    {
                        failed_cache_writes += entries.len();
                    }
                }
            }

            if let Some(app_handle) = app {
                if processed >= total || last_emit.elapsed() >= Duration::from_millis(120) {
                    last_emit = Instant::now();
                    let _ = app_handle.emit(
                        "cadris://ai-analysis-progress",
                        AiAnalysisProgress {
                            root: root_display.clone(),
                            processed: processed.min(total),
                            total,
                            engine: engine_id.clone(),
                            done: false,
                        },
                    );
                    if semantic_models.is_some() {
                        let _ = app_handle.emit(
                            "cadris://semantic-index-progress",
                            SemanticIndexProgress {
                                root: root_display.clone(),
                                processed: processed.min(total),
                                total,
                                indexed: semantic_valid_count,
                                done: false,
                            },
                        );
                    }
                }
            }
        }

        let _ = producer.join();
        flush_batch(
            &mut batch_buffer,
            &mut new_frames,
            &mut pending_db_assistance,
            &mut pending_db_semantic,
            &mut pending_db_faces,
            &mut newly_computed_semantics,
            &mut semantic_valid_count,
        );

        if let Some(db_state) = db {
            if !pending_db_assistance.is_empty()
                && db_state
                    .with_manifest(root_path, |connection, _| {
                        upsert_ai_assistance_cache(connection, &pending_db_assistance)
                    })
                    .is_err()
            {
                failed_cache_writes += pending_db_assistance.len();
            }
            if !pending_db_semantic.is_empty()
                && db_state
                    .with_manifest(root_path, |connection, _| {
                        upsert_semantic_embeddings(connection, &pending_db_semantic)
                    })
                    .is_err()
            {
                failed_cache_writes += pending_db_semantic.len();
            }
            if !pending_db_faces.is_empty()
                && db_state
                    .with_manifest(root_path, |connection, _| {
                        upsert_face_embeddings(connection, &pending_db_faces)
                    })
                    .is_err()
            {
                failed_cache_writes += pending_db_faces.len();
            }
        }
        if newly_computed_semantics > 0 {
            if let Some(sem_state) = semantic_state {
                sem_state.invalidate_vector_cache(Some(root_path));
            }
        }
    }

    let mut frames = Vec::with_capacity(cached_frames.len() + new_frames.len());
    frames.extend(cached_frames);
    frames.extend(new_frames);
    frames.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

    let mut result = finalize_assistance_results(frames);
    if let Some(first) = result.first_mut() {
        first.failed_cache_writes = failed_cache_writes;
    }
    if let Some(db_state) = db {
        let _ = db_state.with_manifest(root_path, |connection, _| {
            enrich_assistance_with_people(connection, &mut result)
        });
    }

    if let Some(app_handle) = app {
        let _ = app_handle.emit(
            "cadris://ai-analysis-progress",
            AiAnalysisProgress {
                root: root_display.clone(),
                processed: total,
                total,
                engine: engine_id,
                done: true,
            },
        );
        if semantic_models.is_some() {
            let _ = app_handle.emit(
                "cadris://semantic-index-progress",
                SemanticIndexProgress {
                    root: root_display,
                    processed: total,
                    total,
                    indexed: semantic_valid_count,
                    done: true,
                },
            );
        }
    }

    Ok(result)
}
