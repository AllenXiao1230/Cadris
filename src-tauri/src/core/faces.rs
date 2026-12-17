use crate::{
    core::{
        ai::{build_download_agent, build_session, ensure_ort_env, file_blake3_hex, FaceBox},
        db::{load_face_embeddings, read_face_person_map, read_person_clusters, DbState},
    },
    models::{
        AiDownloadProgress, AiModelInfo, AssistanceResult, FaceClusterResult, FaceIdModelStatus,
        PersonClusterSummary,
    },
};
use ort::{session::Session, value::Tensor};
use rusqlite::{params, Connection};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::Emitter;

pub const FACE_EMBEDDING_DIM: usize = 512;
pub const FACE_ID_MODEL_SIGNATURE: &str = "arcface-w600k-mbf-v1";
pub const DEFAULT_FACE_CLUSTER_THRESHOLD: f32 = 0.58;
const MAX_CLUSTERS: usize = 4_096;
const MAX_PERSON_NAME_CHARS: usize = 80;

// ArcFace canonical 5-point landmarks on 112x112 aligned face chip.
const ARCFACE_DST_5: [(f32, f32); 5] = [
    (38.2946, 51.6963),
    (73.5318, 51.5014),
    (56.0252, 71.7366),
    (41.5493, 92.3655),
    (70.7299, 92.2041),
];

pub struct FaceIdModelSpec {
    pub id: &'static str,
    pub file_name: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub blake3_hex: &'static str,
}

pub const FACE_ID_MODEL_SPEC: FaceIdModelSpec = FaceIdModelSpec {
    id: "arcface-w600k-mbf",
    file_name: "w600k_mbf.onnx",
    name: "ArcFace MobileFaceNet 人物辨識模型",
    description: "離線提取 512 維人臉特徵向量，驅動本機人物聚類、VIP 主角權重與 Compare 同臉並排對比（支援 Standard 框裁與 Pro 5 點對齊）",
    url: "https://huggingface.co/immich-app/buffalo_s/resolve/0ff1751885575e62e084dff70549ce24a11fa5dc/recognition/model.onnx",
    size_bytes: 13_616_099,
    blake3_hex: "20221a7e588ac322cce2203331bede3a1bb66180744c4a4a41d048b1405b2a0b",
};

#[derive(Clone)]
pub struct FaceIdState {
    models_dir: PathBuf,
    session: Arc<Mutex<Option<Arc<Mutex<Session>>>>>,
    load_lock: Arc<Mutex<()>>,
    download_lock: Arc<Mutex<()>>,
}

impl FaceIdState {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            session: Arc::new(Mutex::new(None)),
            load_lock: Arc::new(Mutex::new(())),
            download_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn model_path(&self) -> PathBuf {
        self.models_dir.join(FACE_ID_MODEL_SPEC.file_name)
    }

    pub fn is_installed(&self) -> bool {
        let path = self.model_path();
        fs::symlink_metadata(&path)
            .map(|meta| {
                !meta.file_type().is_symlink()
                    && meta.file_type().is_file()
                    && meta.len() == FACE_ID_MODEL_SPEC.size_bytes
            })
            .unwrap_or(false)
    }

    pub fn status(&self) -> FaceIdModelStatus {
        let installed = self.is_installed();
        FaceIdModelStatus {
            models_dir: self.models_dir.to_string_lossy().into_owned(),
            installed,
            total_size_bytes: FACE_ID_MODEL_SPEC.size_bytes,
            model: AiModelInfo {
                id: FACE_ID_MODEL_SPEC.id.into(),
                name: FACE_ID_MODEL_SPEC.name.into(),
                description: FACE_ID_MODEL_SPEC.description.into(),
                size_bytes: FACE_ID_MODEL_SPEC.size_bytes,
                installed,
            },
        }
    }

    pub fn download_model(&self, app: &tauri::AppHandle) -> Result<FaceIdModelStatus, String> {
        let _download_guard = self
            .download_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(&self.models_dir)
            .map_err(|error| format!("無法建立人物辨識模型目錄：{error}"))?;
        let target = self.model_path();
        let needs_download = !self.is_installed()
            || !file_blake3_hex(&target)
                .map(|digest| digest.eq_ignore_ascii_case(FACE_ID_MODEL_SPEC.blake3_hex))
                .unwrap_or(false);

        if needs_download {
            let agent = build_download_agent();
            let response = agent
                .get(FACE_ID_MODEL_SPEC.url)
                .header("User-Agent", concat!("Cadris/", env!("CARGO_PKG_VERSION")))
                .call()
                .map_err(|error| format!("下載人物辨識模型失敗：{error}"))?;
            if !response.status().is_success() {
                return Err(format!(
                    "下載人物辨識模型失敗（HTTP {}）",
                    response.status().as_u16()
                ));
            }

            let total_bytes = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(FACE_ID_MODEL_SPEC.size_bytes);
            let max_allowed_bytes = FACE_ID_MODEL_SPEC
                .size_bytes
                .saturating_add(4 * 1024 * 1024);
            if total_bytes > max_allowed_bytes {
                return Err("下載檔案大小超出預期上限，已中止下載".into());
            }

            let temp_name = format!(
                "{}.part.{}",
                FACE_ID_MODEL_SPEC.file_name,
                std::process::id()
            );
            let temp_path = self.models_dir.join(temp_name);
            let _ = fs::remove_file(&temp_path);
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
                .map_err(|error| format!("無法建立模型暫存檔：{error}"))?;

            let mut reader = response.into_body().into_reader();
            let mut buffer = [0_u8; 64 * 1024];
            let mut downloaded: u64 = 0;
            let mut hasher = blake3::Hasher::new();
            let mut last_emitted = std::time::Instant::now();

            let _ = app.emit(
                "cadris://face-id-download-progress",
                AiDownloadProgress {
                    model_id: FACE_ID_MODEL_SPEC.id.into(),
                    model_name: FACE_ID_MODEL_SPEC.name.into(),
                    downloaded_bytes: 0,
                    total_bytes,
                    done: false,
                },
            );

            loop {
                let read = reader.read(&mut buffer).map_err(|error| {
                    let _ = fs::remove_file(&temp_path);
                    format!("讀取人物辨識模型串流失敗：{error}")
                })?;
                if read == 0 {
                    break;
                }
                downloaded = downloaded.saturating_add(read as u64);
                if downloaded > max_allowed_bytes {
                    let _ = fs::remove_file(&temp_path);
                    return Err("下載串流超出預期大小上限，已中止下載".into());
                }
                hasher.update(&buffer[..read]);
                file.write_all(&buffer[..read]).map_err(|error| {
                    let _ = fs::remove_file(&temp_path);
                    format!("寫入模型檔案失敗：{error}")
                })?;
                if last_emitted.elapsed().as_millis() >= 120 {
                    let _ = app.emit(
                        "cadris://face-id-download-progress",
                        AiDownloadProgress {
                            model_id: FACE_ID_MODEL_SPEC.id.into(),
                            model_name: FACE_ID_MODEL_SPEC.name.into(),
                            downloaded_bytes: downloaded,
                            total_bytes: total_bytes.max(downloaded),
                            done: false,
                        },
                    );
                    last_emitted = std::time::Instant::now();
                }
            }
            file.flush().map_err(|error| {
                let _ = fs::remove_file(&temp_path);
                format!("無法完成模型寫入：{error}")
            })?;
            drop(file);

            let digest = hasher.finalize().to_hex().to_string();
            if downloaded != FACE_ID_MODEL_SPEC.size_bytes
                || !digest.eq_ignore_ascii_case(FACE_ID_MODEL_SPEC.blake3_hex)
            {
                let _ = fs::remove_file(&temp_path);
                return Err("人物辨識模型完整性校驗失敗，已移除損毀檔案".into());
            }

            if target.exists() {
                let _ = fs::remove_file(&target);
            }
            fs::rename(&temp_path, &target).map_err(|error| {
                let _ = fs::remove_file(&temp_path);
                format!("無法完成人物辨識模型安裝：{error}")
            })?;

            if let Ok(mut guard) = self.session.lock() {
                *guard = None;
            }
        }

        let _ = app.emit(
            "cadris://face-id-download-progress",
            AiDownloadProgress {
                model_id: FACE_ID_MODEL_SPEC.id.into(),
                model_name: FACE_ID_MODEL_SPEC.name.into(),
                downloaded_bytes: FACE_ID_MODEL_SPEC.size_bytes,
                total_bytes: FACE_ID_MODEL_SPEC.size_bytes,
                done: true,
            },
        );
        Ok(self.status())
    }

    pub fn delete_model(&self) -> Result<FaceIdModelStatus, String> {
        let _download_guard = self
            .download_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let target = self.model_path();
        if fs::symlink_metadata(&target).is_ok() {
            fs::remove_file(&target).map_err(|error| format!("無法刪除人物辨識模型：{error}"))?;
        }
        if let Ok(mut guard) = self.session.lock() {
            *guard = None;
        }
        Ok(self.status())
    }

    pub fn loaded_session(&self) -> Result<Option<Arc<Mutex<Session>>>, String> {
        if !self.is_installed() {
            return Ok(None);
        }
        if let Ok(guard) = self.session.lock() {
            if let Some(existing) = guard.as_ref() {
                return Ok(Some(Arc::clone(existing)));
            }
        }
        let _load_guard = self
            .load_lock
            .lock()
            .map_err(|_| "無法鎖定人物辨識模型載入".to_string())?;
        if let Ok(guard) = self.session.lock() {
            if let Some(existing) = guard.as_ref() {
                return Ok(Some(Arc::clone(existing)));
            }
        }
        let target = self.model_path();
        let digest = file_blake3_hex(&target)?;
        if !digest.eq_ignore_ascii_case(FACE_ID_MODEL_SPEC.blake3_hex) {
            return Err("人物辨識模型完整性校驗失敗，請重新下載".into());
        }
        let env = ensure_ort_env()?;
        let (session, _) = build_session(env, &target)?;
        let shared = Arc::new(Mutex::new(session));
        if let Ok(mut guard) = self.session.lock() {
            *guard = Some(Arc::clone(&shared));
        }
        Ok(Some(shared))
    }
}

/// Bilinearly samples an RGB pixel at floating-point coordinates `(sx, sy)` with edge clamping.
fn sample_rgb_bilinear(rgb: &image::RgbImage, sx: f32, sy: f32) -> [u8; 3] {
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 {
        return [0, 0, 0];
    }
    let x = sx.clamp(0.0, (w - 1) as f32);
    let y = sy.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let p00 = rgb.get_pixel(x0, y0).0;
    let p10 = rgb.get_pixel(x1, y0).0;
    let p01 = rgb.get_pixel(x0, y1).0;
    let p11 = rgb.get_pixel(x1, y1).0;

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    let mut out = [0_u8; 3];
    for c in 0..3 {
        let val =
            p00[c] as f32 * w00 + p10[c] as f32 * w10 + p01[c] as f32 * w01 + p11[c] as f32 * w11;
        out[c] = val.round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Solves closed-form 2D similarity transform (Umeyama without reflection) mapping `src` -> `dst`,
/// returning `(a, b, tx, ty)` such that `dst_x = a*sx - b*sy + tx`, `dst_y = b*sx + a*sy + ty`.
pub fn estimate_similarity_transform(
    src: &[(f32, f32); 5],
    dst: &[(f32, f32); 5],
) -> Option<(f32, f32, f32, f32)> {
    let mut s_mx = 0.0_f64;
    let mut s_my = 0.0_f64;
    let mut d_mx = 0.0_f64;
    let mut d_my = 0.0_f64;
    for i in 0..5 {
        s_mx += f64::from(src[i].0);
        s_my += f64::from(src[i].1);
        d_mx += f64::from(dst[i].0);
        d_my += f64::from(dst[i].1);
    }
    s_mx /= 5.0;
    s_my /= 5.0;
    d_mx /= 5.0;
    d_my /= 5.0;

    let mut denom = 0.0_f64;
    let mut num_a = 0.0_f64;
    let mut num_b = 0.0_f64;
    for i in 0..5 {
        let ux = f64::from(src[i].0) - s_mx;
        let uy = f64::from(src[i].1) - s_my;
        let vx = f64::from(dst[i].0) - d_mx;
        let vy = f64::from(dst[i].1) - d_my;
        denom += ux * ux + uy * uy;
        num_a += ux * vx + uy * vy;
        num_b += ux * vy - uy * vx;
    }
    if !denom.is_finite() || denom < 1e-6 {
        return None;
    }
    let a = num_a / denom;
    let b = num_b / denom;
    let det = a * a + b * b;
    if !det.is_finite() || det < 1e-6 {
        return None;
    }
    let tx = d_mx - (a * s_mx - b * s_my);
    let ty = d_my - (b * s_mx + a * s_my);
    Some((a as f32, b as f32, tx as f32, ty as f32))
}

/// Aligns a detected face into a 112x112 RGB chip for ArcFace.
/// Uses exact 5-point Umeyama similarity alignment when SCRFD landmarks are present,
/// and falls back to a padded square crop when only a bounding box is available (UltraFace).
pub fn align_face_112(rgb: &image::RgbImage, face: &FaceBox) -> image::RgbImage {
    const OUT_SIZE: u32 = 112;
    let (img_w, img_h) = rgb.dimensions();
    let mut chip = image::RgbImage::new(OUT_SIZE, OUT_SIZE);
    if img_w == 0 || img_h == 0 {
        return chip;
    }

    if let Some(landmarks) = face.landmarks {
        let src_px = landmarks.map(|(nx, ny)| (nx * img_w as f32, ny * img_h as f32));
        if let Some((a, b, tx, ty)) = estimate_similarity_transform(&src_px, &ARCFACE_DST_5) {
            let det = a * a + b * b;
            for y in 0..OUT_SIZE {
                let dy = y as f32 - ty;
                for x in 0..OUT_SIZE {
                    let dx = x as f32 - tx;
                    let sx = (a * dx + b * dy) / det;
                    let sy = (-b * dx + a * dy) / det;
                    chip.put_pixel(x, y, image::Rgb(sample_rgb_bilinear(rgb, sx, sy)));
                }
            }
            return chip;
        }
    }

    // Fallback: padded square crop around face box.
    let bx1 = face.x1.clamp(0.0, 1.0) * img_w as f32;
    let by1 = face.y1.clamp(0.0, 1.0) * img_h as f32;
    let bx2 = face.x2.clamp(0.0, 1.0) * img_w as f32;
    let by2 = face.y2.clamp(0.0, 1.0) * img_h as f32;
    let bw = (bx2 - bx1).max(4.0);
    let bh = (by2 - by1).max(4.0);
    let side = bw.max(bh) * 1.18;
    let cx = (bx1 + bx2) * 0.5;
    let cy = (by1 + by2) * 0.5;
    let start_x = cx - side * 0.5;
    let start_y = cy - side * 0.5;
    let step = side / OUT_SIZE as f32;
    for y in 0..OUT_SIZE {
        let sy = start_y + (y as f32 + 0.5) * step;
        for x in 0..OUT_SIZE {
            let sx = start_x + (x as f32 + 0.5) * step;
            chip.put_pixel(x, y, image::Rgb(sample_rgb_bilinear(rgb, sx, sy)));
        }
    }
    chip
}

/// Runs `w600k_mbf.onnx` on an aligned 112x112 RGB chip and returns an L2-normalized 512-dim vector.
pub fn embed_face_112(session_mutex: &Mutex<Session>, chip: &image::RgbImage) -> Option<Vec<f32>> {
    const SIZE: usize = 112;
    const PLANE: usize = SIZE * SIZE;
    if chip.width() != SIZE as u32 || chip.height() != SIZE as u32 {
        return None;
    }
    let mut input = vec![0.0_f32; 3 * PLANE];
    for (idx, px) in chip.as_raw().as_chunks::<3>().0.iter().enumerate() {
        input[idx] = (px[0] as f32 - 127.5) / 127.5;
        input[PLANE + idx] = (px[1] as f32 - 127.5) / 127.5;
        input[2 * PLANE + idx] = (px[2] as f32 - 127.5) / 127.5;
    }
    let tensor = Tensor::from_array(([1_usize, 3, SIZE, SIZE], input)).ok()?;
    let mut session = session_mutex.lock().ok()?;
    let outputs = session.run(ort::inputs![tensor]).ok()?;
    if outputs.len() == 0 {
        return None;
    }
    let (_, raw) = outputs[0].try_extract_tensor::<f32>().ok()?;
    if raw.len() != FACE_EMBEDDING_DIM {
        return None;
    }
    normalize_embedding(raw)
}

pub fn normalize_embedding(raw: &[f32]) -> Option<Vec<f32>> {
    if raw.is_empty() {
        return None;
    }
    let mut sum_sq = 0.0_f64;
    for &value in raw {
        if !value.is_finite() {
            return None;
        }
        sum_sq += f64::from(value) * f64::from(value);
    }
    let norm = sum_sq.sqrt();
    if !norm.is_finite() || norm < 1e-6 {
        return None;
    }
    let inv = (1.0 / norm) as f32;
    Some(raw.iter().map(|&v| v * inv).collect())
}

fn cosine_dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(&x, &y)| x * y).sum()
}

struct RunningCentroid {
    person_id: Option<i64>,
    sum: Vec<f32>,
    unit: Vec<f32>,
    count: usize,
    cover_path: String,
    cover_face_index: usize,
}

impl RunningCentroid {
    fn new(
        person_id: Option<i64>,
        seed: &[f32],
        cover_path: String,
        cover_face_index: usize,
    ) -> Self {
        Self {
            person_id,
            sum: seed.to_vec(),
            unit: seed.to_vec(),
            count: 1,
            cover_path,
            cover_face_index,
        }
    }

    fn add(&mut self, vec: &[f32]) {
        for (dst, &src) in self.sum.iter_mut().zip(vec.iter()) {
            *dst += src;
        }
        self.count += 1;
        if let Some(normalized) = normalize_embedding(&self.sum) {
            self.unit = normalized;
        }
    }
}

/// Clusters all stored face embeddings in the library into `person_clusters`, preserving
/// existing named/VIP clusters while assigning new faces and forming new clusters incrementally.
pub fn cluster_library_people(
    root: &Path,
    db: &DbState,
    threshold: Option<f32>,
) -> Result<FaceClusterResult, String> {
    let raw_threshold = threshold.unwrap_or(DEFAULT_FACE_CLUSTER_THRESHOLD);
    let threshold = if raw_threshold.is_finite() {
        raw_threshold.clamp(0.35, 0.90)
    } else {
        DEFAULT_FACE_CLUSTER_THRESHOLD
    };
    db.with_manifest(root, |connection, _| {
        cluster_people_in_connection(connection, threshold)
    })
}

pub fn cluster_people_in_connection(
    connection: &mut Connection,
    threshold: f32,
) -> Result<FaceClusterResult, String> {
    let embeddings = load_face_embeddings(connection, FACE_ID_MODEL_SIGNATURE, FACE_EMBEDDING_DIM)?;
    let total_faces = embeddings.len();
    if embeddings.is_empty() {
        let people = list_people_in_connection(connection)?;
        return Ok(FaceClusterResult {
            people,
            total_faces: 0,
            newly_clustered: 0,
        });
    }

    let existing_clusters = read_person_clusters(connection)?;
    let existing_ids: HashSet<i64> = existing_clusters.iter().map(|c| c.id).collect();
    let mut existing_centroids: HashMap<i64, RunningCentroid> = HashMap::new();

    for entry in &embeddings {
        if let Some(pid) = entry.person_id.filter(|id| existing_ids.contains(id)) {
            existing_centroids
                .entry(pid)
                .and_modify(|centroid| centroid.add(&entry.embedding))
                .or_insert_with(|| {
                    RunningCentroid::new(
                        Some(pid),
                        &entry.embedding,
                        entry.relative_path.clone(),
                        entry.face_index,
                    )
                });
        }
    }

    let mut centroids: Vec<RunningCentroid> = existing_centroids.into_values().collect();
    let mut assignments: Vec<(String, usize, usize)> = Vec::new();
    let mut newly_clustered = 0_usize;

    for entry in &embeddings {
        if entry.person_id.is_some_and(|id| existing_ids.contains(&id)) {
            continue;
        }
        let mut best_idx: Option<usize> = None;
        let mut best_sim = threshold;
        for (idx, centroid) in centroids.iter().enumerate() {
            let sim = cosine_dot(&entry.embedding, &centroid.unit);
            if sim >= best_sim {
                best_sim = sim;
                best_idx = Some(idx);
            }
        }
        let target_idx = match best_idx {
            Some(idx) => {
                centroids[idx].add(&entry.embedding);
                idx
            }
            None => {
                if centroids.len() >= MAX_CLUSTERS {
                    continue;
                }
                let idx = centroids.len();
                centroids.push(RunningCentroid::new(
                    None,
                    &entry.embedding,
                    entry.relative_path.clone(),
                    entry.face_index,
                ));
                idx
            }
        };
        assignments.push((entry.relative_path.clone(), entry.face_index, target_idx));
        newly_clustered += 1;
    }

    if !assignments.is_empty() {
        let mut next_person_number = existing_clusters.len() + 1;
        let tx = connection
            .transaction()
            .map_err(|error| format!("無法開始儲存人物聚類：{error}"))?;
        {
            let mut insert_person = tx
                .prepare_cached(
                    "INSERT INTO person_clusters(name, is_vip, cover_path, cover_face_index, created_at, updated_at)
                     VALUES (?1, 0, ?2, ?3, unixepoch(), unixepoch())",
                )
                .map_err(|error| format!("無法建立人物群組：{error}"))?;
            let mut assign_face = tx
                .prepare_cached(
                    "UPDATE face_embeddings SET person_id = ?1, updated_at = unixepoch()
                     WHERE relative_path = ?2 AND face_index = ?3",
                )
                .map_err(|error| format!("無法更新人臉歸屬：{error}"))?;

            // Create DB rows for brand-new centroids ordered by size descending so "人物 1" is most frequent.
            let mut new_indices: Vec<usize> = centroids
                .iter()
                .enumerate()
                .filter_map(|(idx, c)| c.person_id.is_none().then_some(idx))
                .collect();
            new_indices.sort_by(|&a, &b| centroids[b].count.cmp(&centroids[a].count));
            for idx in new_indices {
                let name = format!("人物 {next_person_number}");
                next_person_number += 1;
                insert_person
                    .execute(params![
                        name,
                        &centroids[idx].cover_path,
                        centroids[idx].cover_face_index as i64
                    ])
                    .map_err(|error| format!("無法寫入人物群組：{error}"))?;
                centroids[idx].person_id = Some(tx.last_insert_rowid());
            }

            for (path, face_index, centroid_idx) in &assignments {
                if let Some(pid) = centroids[*centroid_idx].person_id {
                    assign_face
                        .execute(params![pid, path, *face_index as i64])
                        .map_err(|error| format!("無法寫入人臉群組對應：{error}"))?;
                }
            }
        }
        tx.commit()
            .map_err(|error| format!("無法完成人物聚類儲存：{error}"))?;
    }

    let people = list_people_in_connection(connection)?;
    Ok(FaceClusterResult {
        people,
        total_faces,
        newly_clustered,
    })
}

pub fn list_library_people(root: &Path, db: &DbState) -> Result<Vec<PersonClusterSummary>, String> {
    db.with_manifest(root, |connection, _| list_people_in_connection(connection))
}

pub fn list_people_in_connection(
    connection: &Connection,
) -> Result<Vec<PersonClusterSummary>, String> {
    let clusters = read_person_clusters(connection)?;
    if clusters.is_empty() {
        return Ok(Vec::new());
    }
    let mut statement = connection
        .prepare_cached(
            "SELECT person_id, relative_path, face_index, x1, y1, x2, y2
             FROM face_embeddings
             WHERE person_id IS NOT NULL
             ORDER BY relative_path ASC, face_index ASC",
        )
        .map_err(|error| format!("無法讀取人物人臉列表：{error}"))?;
    let mut face_counts: HashMap<i64, usize> = HashMap::new();
    let mut photo_paths_map: HashMap<i64, Vec<String>> = HashMap::new();
    let mut boxes_map: HashMap<(i64, String, usize), [f32; 4]> = HashMap::new();
    let mut first_face_map: HashMap<i64, (String, [f32; 4])> = HashMap::new();

    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?.max(0) as usize,
                [
                    row.get::<_, f64>(3)? as f32,
                    row.get::<_, f64>(4)? as f32,
                    row.get::<_, f64>(5)? as f32,
                    row.get::<_, f64>(6)? as f32,
                ],
            ))
        })
        .map_err(|error| format!("無法讀取人物人臉列表：{error}"))?;

    for row in rows {
        let (pid, path, face_index, rect) =
            row.map_err(|error| format!("無法讀取人物人臉列表：{error}"))?;
        *face_counts.entry(pid).or_insert(0) += 1;
        let paths = photo_paths_map.entry(pid).or_default();
        if paths.last().map(String::as_str) != Some(path.as_str()) {
            paths.push(path.clone());
        }
        boxes_map.insert((pid, path.clone(), face_index), rect);
        first_face_map.entry(pid).or_insert((path, rect));
    }

    let mut summaries = Vec::with_capacity(clusters.len());
    for cluster in clusters {
        let face_count = face_counts.get(&cluster.id).copied().unwrap_or(0);
        if face_count == 0 && !cluster.is_vip {
            continue;
        }
        let photo_paths = photo_paths_map.remove(&cluster.id).unwrap_or_default();
        let photo_count = photo_paths.len();
        let (cover_path, cover_face_box) = match cluster.cover_path {
            Some(ref path)
                if boxes_map.contains_key(&(
                    cluster.id,
                    path.clone(),
                    cluster.cover_face_index,
                )) =>
            {
                (
                    Some(path.clone()),
                    boxes_map
                        .get(&(cluster.id, path.clone(), cluster.cover_face_index))
                        .copied(),
                )
            }
            _ => first_face_map
                .get(&cluster.id)
                .map(|(path, rect)| (Some(path.clone()), Some(*rect)))
                .unwrap_or((None, None)),
        };
        summaries.push(PersonClusterSummary {
            id: cluster.id,
            name: cluster.name,
            is_vip: cluster.is_vip,
            face_count,
            photo_count,
            cover_path,
            cover_face_box,
            photo_paths,
        });
    }

    summaries.sort_by(|a, b| {
        b.is_vip
            .cmp(&a.is_vip)
            .then_with(|| b.photo_count.cmp(&a.photo_count))
            .then_with(|| b.face_count.cmp(&a.face_count))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(summaries)
}

pub fn update_person_cluster(
    root: &Path,
    db: &DbState,
    person_id: i64,
    name: Option<String>,
    is_vip: Option<bool>,
) -> Result<Vec<PersonClusterSummary>, String> {
    db.with_manifest(root, |connection, _| {
        if let Some(raw_name) = name {
            let trimmed: String = raw_name
                .trim()
                .chars()
                .filter(|ch| !ch.is_control())
                .take(MAX_PERSON_NAME_CHARS)
                .collect();
            if trimmed.is_empty() {
                return Err("人物名稱不能為空白".into());
            }
            connection
                .execute(
                    "UPDATE person_clusters SET name = ?1, updated_at = unixepoch() WHERE id = ?2",
                    params![trimmed, person_id],
                )
                .map_err(|error| format!("無法更新人物名稱：{error}"))?;
        }
        if let Some(vip) = is_vip {
            connection
                .execute(
                    "UPDATE person_clusters SET is_vip = ?1, updated_at = unixepoch() WHERE id = ?2",
                    params![i64::from(vip), person_id],
                )
                .map_err(|error| format!("無法更新 VIP 狀態：{error}"))?;
        }
        list_people_in_connection(connection)
    })
}

pub fn merge_person_clusters(
    root: &Path,
    db: &DbState,
    target_id: i64,
    source_ids: Vec<i64>,
) -> Result<Vec<PersonClusterSummary>, String> {
    let mut seen = HashSet::new();
    let sources: Vec<i64> = source_ids
        .into_iter()
        .filter(|&id| id != target_id && seen.insert(id))
        .take(512)
        .collect();
    if sources.is_empty() {
        return list_library_people(root, db);
    }
    db.with_manifest(root, |connection, _| {
        let tx = connection
            .transaction()
            .map_err(|error| format!("無法開始合併人物群組：{error}"))?;
        {
            let target_exists: bool = tx
                .query_row(
                    "SELECT COUNT(*) FROM person_clusters WHERE id = ?1",
                    [target_id],
                    |row| row.get::<_, i64>(0),
                )
                .map(|count| count > 0)
                .unwrap_or(false);
            if !target_exists {
                return Err("找不到目標人物群組".into());
            }
            let mut any_vip = false;
            for &src_id in &sources {
                if let Ok(vip) = tx.query_row(
                    "SELECT is_vip FROM person_clusters WHERE id = ?1",
                    [src_id],
                    |row| row.get::<_, i64>(0),
                ) {
                    if vip != 0 {
                        any_vip = true;
                    }
                }
                tx.execute(
                    "UPDATE face_embeddings SET person_id = ?1, updated_at = unixepoch() WHERE person_id = ?2",
                    params![target_id, src_id],
                )
                .map_err(|error| format!("無法轉移人臉群組：{error}"))?;
                tx.execute("DELETE FROM person_clusters WHERE id = ?1", [src_id])
                    .map_err(|error| format!("無法移除已合併人物：{error}"))?;
            }
            if any_vip {
                tx.execute(
                    "UPDATE person_clusters SET is_vip = 1, updated_at = unixepoch() WHERE id = ?1",
                    [target_id],
                )
                .map_err(|error| format!("無法保留 VIP 標記：{error}"))?;
            }
        }
        tx.commit()
            .map_err(|error| format!("無法完成人物合併：{error}"))?;
        list_people_in_connection(connection)
    })
}

/// Attaches person identities & VIP flags to assistance results, sorts VIP faces first
/// (so `E` key jumps to VIP faces first), and applies VIP-aware blink/blur/quality weighting
/// so background strangers blinking or out-of-focus never penalize a sharp VIP portrait.
pub fn enrich_assistance_with_people(
    connection: &Connection,
    results: &mut [AssistanceResult],
) -> Result<(), String> {
    let assignments = read_face_person_map(connection)?;
    if assignments.is_empty() {
        return Ok(());
    }
    for result in results.iter_mut() {
        if result.faces.is_empty() {
            continue;
        }
        let mut any_vip = false;
        for (face_index, face) in result.faces.iter_mut().enumerate() {
            if let Some((person_id, person_name, is_vip)) =
                assignments.get(&(result.relative_path.clone(), face_index))
            {
                face.person_id = Some(*person_id);
                face.person_name = Some(person_name.clone());
                face.is_vip = *is_vip;
                if *is_vip {
                    any_vip = true;
                }
            }
        }
        if any_vip {
            // Sort VIP faces first, preserving relative sharpness ordering within each group.
            result.faces.sort_by(|a, b| {
                b.is_vip
                    .cmp(&a.is_vip)
                    .then_with(|| b.sharpness_score.cmp(&a.sharpness_score))
            });
            let vip_blink = result
                .faces
                .iter()
                .filter(|f| f.is_vip)
                .any(|f| f.eyes_closed);
            let best_vip_sharpness = result
                .faces
                .iter()
                .filter(|f| f.is_vip)
                .map(|f| f.sharpness_score)
                .max()
                .unwrap_or(result.sharpness_score);
            result.blink_hint = vip_blink;
            result.blur_hint = best_vip_sharpness < 34;
            if vip_blink {
                result.eye_hint = Some("VIP 人物疑似閉眼".into());
            } else {
                if result
                    .eye_hint
                    .as_deref()
                    .is_some_and(|hint| hint.contains("閉眼"))
                {
                    result.eye_hint = Some(format!("VIP 清晰度 {best_vip_sharpness}"));
                }
                if !result.blur_hint {
                    result.quality_score = result.quality_score.saturating_add(6).min(100);
                }
            }
        }
    }
    Ok(())
}
