use crate::{
    core::{
        ai::{build_download_agent, ensure_ort_env, file_blake3_hex},
        db::{
            count_legacy_semantic_embeddings, count_semantic_embeddings, load_semantic_embeddings,
            read_indexed_photos, semantic_file_versions, upsert_semantic_embeddings,
            CachedSemanticEmbedding, DbState,
        },
        paths::{library_photo_path, modified_at, unique_library_paths, worker_count},
        thumbnails::{
            extract_embedded_jpeg_preview, read_raw_exif_orientation, thumbnail_path,
            valid_thumbnail_cache,
        },
    },
    models::{
        AiDownloadProgress, AiModelInfo, SemanticIndexProgress, SemanticIndexResult,
        SemanticModelStatus, SemanticSearchMatch, SemanticTagSuggestion, ThumbnailVariant,
        VisualSimilarityCluster,
    },
};
use fast_image_resize as fir;
use image::ImageDecoder;
use ort::{
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use rayon::prelude::*;
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::Instant,
};
use tauri::Emitter;
use tokenizers::{EncodeOptions, Tokenizer};

thread_local! {
    static SEMANTIC_RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}

pub const SIGLIP2_IMAGE_SIZE: u32 = 224;
pub const SIGLIP2_MAX_TOKENS: usize = 64;
pub const SIGLIP2_EMBEDDING_DIM: usize = 768;
const SIGLIP2_PAD_TOKEN_ID: i64 = 0;
const SIGLIP2_EOS_TOKEN_ID: i64 = 1;
const SIGLIP2_MIN_TEXT_SCORE: f32 = 0.05;
const SIGLIP2_MAX_QUERY_CHARS: usize = 512;
const SPARSE_NEIGHBOR_FLOOR: f32 = 0.70;
const SPARSE_NEIGHBOR_CAP: usize = 24;
const MAX_PAIRWISE_CLUSTER_ITEMS: usize = 12_000;
const LARGE_LIBRARY_WINDOW: usize = 512;
pub const SEMANTIC_BATCH_SIZE: usize = 12;
pub const SEMANTIC_MODEL_SIGNATURE: &str = "siglip2-base-p16-224-int8-v1";

const LEGACY_CLIP_FILES: [&str; 3] = [
    "clip_vit_b32_vision_int8.onnx",
    "clip_vit_b32_text_int8.onnx",
    "clip_tokenizer.json",
];

#[derive(Clone, Copy)]
struct SemanticSpec {
    id: &'static str,
    file_name: &'static str,
    name: &'static str,
    description: &'static str,
    url: &'static str,
    size_bytes: u64,
    blake3_hex: &'static str,
}

const SIGLIP2_VISION_SPEC: SemanticSpec = SemanticSpec {
    id: "siglip2-vision-int8",
    file_name: "siglip2_base_p16_224_vision_int8.onnx",
    name: "SigLIP 2 Base 視覺編碼器（INT8）",
    description: "將照片轉換為 768 維多語語意向量（f16 快取於 SQLite），同時驅動搜尋與視覺分群（Apache 2.0）",
    url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/dedd1e35000301332db9d8d769b3c0f9d5af72ad/onnx/vision_model_int8.onnx",
    size_bytes: 94_553_333,
    blake3_hex: "85bfb080c82005a4423e3ddfac21ebd9e615499fca70fed7cb553eb296832ba2",
};

const SIGLIP2_TEXT_SPEC: SemanticSpec = SemanticSpec {
    id: "siglip2-text-int8",
    file_name: "siglip2_base_p16_224_text_int8.onnx",
    name: "SigLIP 2 Base 多語文字編碼器（INT8）",
    description: "原生支援繁簡中文、英文與日文自然語言描述，毫秒內比對全圖庫照片語意",
    url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/dedd1e35000301332db9d8d769b3c0f9d5af72ad/onnx/text_model_int8.onnx",
    size_bytes: 283_438_275,
    blake3_hex: "a5c20b92a1217d4001c0f499e48e57c7f1f95eec59510dea87d62953b4008833",
};

const SIGLIP2_TOKENIZER_SPEC: SemanticSpec = SemanticSpec {
    id: "siglip2-tokenizer",
    file_name: "siglip2_tokenizer.json",
    name: "SigLIP 2 多語分詞器",
    description: "Gemma 256K 多語詞彙表，完整覆蓋繁簡中文、日文與英文細粒度描述",
    url: "https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/dedd1e35000301332db9d8d769b3c0f9d5af72ad/tokenizer.json",
    size_bytes: 34_363_039,
    blake3_hex: "8a31cc8f07b9c073ae104d8c79302f5e325cd4e73df81cde2f7e07d05bf1bdab",
};

const SEMANTIC_SPECS: [SemanticSpec; 3] = [
    SIGLIP2_VISION_SPEC,
    SIGLIP2_TEXT_SPEC,
    SIGLIP2_TOKENIZER_SPEC,
];

pub struct Siglip2Tokenizer {
    inner: Tokenizer,
}

impl Siglip2Tokenizer {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let inner = tokenizers::from_file(path)
            .map_err(|error| format!("無法載入 SigLIP 2 分詞器：{error}"))?;
        Ok(Self { inner })
    }

    pub fn encode(&self, text: &str) -> Result<Vec<i64>, String> {
        // Cap query length before lowercasing/BPE tokenization (SigLIP 2 only uses 64 tokens).
        let bounded: String = text.trim().chars().take(SIGLIP2_MAX_QUERY_CHARS).collect();
        let normalized = bounded.to_lowercase();
        let encodings = self
            .inner
            .encode(normalized.as_str(), &EncodeOptions::default())
            .wait()
            .map_err(|error| format!("無法對搜尋詞分詞：{error}"))?;
        let raw_ids = encodings
            .first()
            .map(|encoding| encoding.ids())
            .unwrap_or(&[]);
        let mut ids = Vec::with_capacity(SIGLIP2_MAX_TOKENS);
        if raw_ids.len() > SIGLIP2_MAX_TOKENS {
            ids.extend(
                raw_ids[..SIGLIP2_MAX_TOKENS - 1]
                    .iter()
                    .map(|&id| i64::from(id)),
            );
            ids.push(SIGLIP2_EOS_TOKEN_ID);
        } else {
            ids.extend(raw_ids.iter().map(|&id| i64::from(id)));
            if ids.is_empty() {
                ids.push(SIGLIP2_EOS_TOKEN_ID);
            }
            while ids.len() < SIGLIP2_MAX_TOKENS {
                ids.push(SIGLIP2_PAD_TOKEN_ID);
            }
        }
        Ok(ids)
    }
}

pub struct LoadedSemanticModels {
    vision: Mutex<Session>,
    text: Mutex<Session>,
    tokenizer: Siglip2Tokenizer,
}

pub struct LibraryVectorIndex {
    root: PathBuf,
    dimensions: usize,
    paths: Vec<String>,
    path_to_idx: HashMap<String, usize>,
    matrix: Vec<f32>,
    sparse_neighbors: OnceLock<Vec<Vec<(usize, f32)>>>,
}

impl LibraryVectorIndex {
    pub fn from_rows(
        root: PathBuf,
        dimensions: usize,
        paths: Vec<String>,
        matrix: Vec<f32>,
    ) -> Self {
        let path_to_idx = paths
            .iter()
            .enumerate()
            .map(|(index, path)| (path.clone(), index))
            .collect();
        Self {
            root,
            dimensions,
            paths,
            path_to_idx,
            matrix,
            sparse_neighbors: OnceLock::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    fn row(&self, idx: usize) -> &[f32] {
        let start = idx * self.dimensions;
        &self.matrix[start..start + self.dimensions]
    }

    pub fn rank_query(
        &self,
        query: &[f32],
        limit: usize,
        min_score: f32,
        exclude_path: Option<&str>,
    ) -> Vec<SemanticSearchMatch> {
        if self.is_empty() || query.len() != self.dimensions {
            return Vec::new();
        }
        let limit = limit.clamp(1, 500);
        let mut scored: Vec<SemanticSearchMatch> = self
            .matrix
            .par_chunks_exact(self.dimensions)
            .enumerate()
            .filter_map(|(idx, vector)| {
                let path = &self.paths[idx];
                if exclude_path.is_some_and(|excluded| excluded == path.as_str()) {
                    return None;
                }
                let score = dot_product(query, vector);
                (score.is_finite() && score >= min_score).then(|| SemanticSearchMatch {
                    relative_path: path.clone(),
                    score,
                })
            })
            .collect();
        let cmp = |a: &SemanticSearchMatch, b: &SemanticSearchMatch| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.relative_path.cmp(&b.relative_path))
        };
        if scored.len() > limit {
            scored.select_nth_unstable_by(limit, cmp);
            scored.truncate(limit);
        }
        scored.sort_unstable_by(cmp);
        scored
    }

    pub fn find_similar(
        &self,
        target_relative_path: &str,
        limit: usize,
        min_similarity: f32,
    ) -> Option<Vec<SemanticSearchMatch>> {
        let &target_idx = self.path_to_idx.get(target_relative_path)?;
        let query = self.row(target_idx);
        Some(self.rank_query(query, limit, min_similarity, Some(target_relative_path)))
    }

    fn sparse_neighbors(&self) -> &[Vec<(usize, f32)>] {
        self.sparse_neighbors.get_or_init(|| {
            let n = self.paths.len();
            let dims = self.dimensions;
            if n < 2 || dims == 0 {
                return vec![Vec::new(); n];
            }
            let max_span = if n <= MAX_PAIRWISE_CLUSTER_ITEMS {
                n
            } else {
                LARGE_LIBRARY_WINDOW
            };
            (0..n)
                .into_par_iter()
                .map(|i| {
                    let vi = &self.matrix[i * dims..(i + 1) * dims];
                    let end = (i + 1 + max_span).min(n);
                    let mut neighbors: Vec<(usize, f32)> = Vec::new();
                    for j in (i + 1)..end {
                        let vj = &self.matrix[j * dims..(j + 1) * dims];
                        let sim = dot_product(vi, vj);
                        if sim.is_finite() && sim >= SPARSE_NEIGHBOR_FLOOR {
                            neighbors.push((j, sim));
                        }
                    }
                    if neighbors.len() > SPARSE_NEIGHBOR_CAP {
                        neighbors.select_nth_unstable_by(SPARSE_NEIGHBOR_CAP, |a, b| {
                            b.1.total_cmp(&a.1)
                        });
                        neighbors.truncate(SPARSE_NEIGHBOR_CAP);
                    }
                    neighbors
                })
                .collect()
        })
    }

    pub fn cluster_by_threshold(&self, threshold: f32) -> Vec<VisualSimilarityCluster> {
        let n = self.paths.len();
        if n < 2 {
            return Vec::new();
        }
        let threshold = if threshold.is_finite() {
            threshold.clamp(SPARSE_NEIGHBOR_FLOOR, 0.99)
        } else {
            0.86
        };
        let neighbors = self.sparse_neighbors();
        let mut parent: Vec<usize> = (0..n).collect();
        for (i, edges) in neighbors.iter().enumerate() {
            for &(j, sim) in edges {
                if sim >= threshold {
                    union_sets(&mut parent, i, j);
                }
            }
        }
        let mut groups: HashMap<usize, Vec<String>> = HashMap::new();
        for (i, path) in self.paths.iter().enumerate() {
            let root = find_root(&mut parent, i);
            groups.entry(root).or_default().push(path.clone());
        }
        let mut clusters: Vec<VisualSimilarityCluster> = groups
            .into_values()
            .filter_map(|mut paths| {
                if paths.len() < 2 {
                    return None;
                }
                paths.sort();
                let id = format!("visual:{}", paths[0]);
                Some(VisualSimilarityCluster { id, paths })
            })
            .collect();
        clusters.sort_by(|a, b| a.id.cmp(&b.id));
        clusters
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

struct CachedIndex {
    token: i64,
    index: Arc<LibraryVectorIndex>,
}

#[derive(Clone)]
pub struct SemanticState {
    models_dir: PathBuf,
    loaded: Arc<Mutex<Option<Arc<LoadedSemanticModels>>>>,
    download_lock: Arc<Mutex<()>>,
    vector_cache: Arc<Mutex<Option<CachedIndex>>>,
}

impl SemanticState {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            loaded: Arc::new(Mutex::new(None)),
            download_lock: Arc::new(Mutex::new(())),
            vector_cache: Arc::new(Mutex::new(None)),
        }
    }

    pub fn invalidate_vector_cache(&self, root: Option<&Path>) {
        if let Ok(mut guard) = self.vector_cache.lock() {
            let should_clear = match (guard.as_ref(), root) {
                (Some(cached), Some(target)) => cached.index.root == target,
                (Some(_), None) => true,
                (None, _) => false,
            };
            if should_clear {
                *guard = None;
            }
        }
    }

    pub fn load_vector_index(
        &self,
        root: &Path,
        db: &DbState,
    ) -> Result<Arc<LibraryVectorIndex>, String> {
        // Check and publish under the same manifest lock as index mutations.
        db.with_manifest(root, |connection, _| {
            let token: i64 = connection
                .query_row("SELECT token FROM vector_revision", [], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            let mut cache = self.vector_cache.lock().map_err(|_| "語意快取無法使用")?;
            if let Some(hit) = cache
                .as_ref()
                .filter(|hit| hit.index.root == root && hit.token == token)
            {
                return Ok(hit.index.clone());
            }
            let (paths, matrix) = load_semantic_embeddings(
                connection,
                SEMANTIC_MODEL_SIGNATURE,
                SIGLIP2_EMBEDDING_DIM,
            )?;
            let index = Arc::new(LibraryVectorIndex::from_rows(
                root.to_path_buf(),
                SIGLIP2_EMBEDDING_DIM,
                paths,
                matrix,
            ));
            *cache = Some(CachedIndex {
                token,
                index: index.clone(),
            });
            Ok(index)
        })
    }

    fn model_path(&self, spec: SemanticSpec) -> PathBuf {
        self.models_dir.join(spec.file_name)
    }

    fn is_installed(&self, spec: SemanticSpec) -> bool {
        let path = self.model_path(spec);
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return false;
        };
        metadata.file_type().is_file() && metadata.len() == spec.size_bytes
    }

    fn verify_installed(&self, spec: SemanticSpec) -> bool {
        let path = self.model_path(spec);
        self.is_installed(spec)
            && file_blake3_hex(&path)
                .map(|hash| hash.eq_ignore_ascii_case(spec.blake3_hex))
                .unwrap_or(false)
    }

    fn cleanup_legacy_clip_files(&self) {
        for legacy in LEGACY_CLIP_FILES {
            let path = self.models_dir.join(legacy);
            if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_file()) {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub fn status(&self) -> SemanticModelStatus {
        let models: Vec<AiModelInfo> = SEMANTIC_SPECS
            .iter()
            .map(|spec| AiModelInfo {
                id: spec.id.into(),
                name: spec.name.into(),
                description: spec.description.into(),
                size_bytes: spec.size_bytes,
                installed: self.is_installed(*spec),
            })
            .collect();
        let all_installed = models.iter().all(|model| model.installed);
        let total_size_bytes = SEMANTIC_SPECS.iter().map(|spec| spec.size_bytes).sum();
        SemanticModelStatus {
            models_dir: self.models_dir.to_string_lossy().into_owned(),
            all_installed,
            models,
            total_size_bytes,
        }
    }

    pub fn download_models(&self, app: &tauri::AppHandle) -> Result<SemanticModelStatus, String> {
        let _guard = self
            .download_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(&self.models_dir)
            .map_err(|error| format!("無法建立語意模型目錄：{error}"))?;
        let agent = build_download_agent();

        for spec in SEMANTIC_SPECS {
            let target = self.model_path(spec);
            if self.is_installed(spec)
                && file_blake3_hex(&target)
                    .map(|hash| hash.eq_ignore_ascii_case(spec.blake3_hex))
                    .unwrap_or(false)
            {
                let _ = app.emit(
                    "cadris://semantic-download-progress",
                    AiDownloadProgress {
                        model_id: spec.id.into(),
                        model_name: spec.name.into(),
                        downloaded_bytes: spec.size_bytes,
                        total_bytes: spec.size_bytes,
                        done: true,
                    },
                );
                continue;
            }
            let tmp = self.models_dir.join(format!("{}.download", spec.file_name));
            let _ = fs::remove_file(&tmp);

            let _ = app.emit(
                "cadris://semantic-download-progress",
                AiDownloadProgress {
                    model_id: spec.id.into(),
                    model_name: spec.name.into(),
                    downloaded_bytes: 0,
                    total_bytes: spec.size_bytes,
                    done: false,
                },
            );

            let mut response = agent
                .get(spec.url)
                .header("User-Agent", concat!("Cadris/", env!("CARGO_PKG_VERSION")))
                .call()
                .map_err(|error| format!("下載 {} 失敗：{error}", spec.name))?;
            if !response.status().is_success() {
                return Err(format!(
                    "下載 {} 失敗：伺服器回應狀態碼 {}",
                    spec.name,
                    response.status().as_u16()
                ));
            }
            let max_allowed_bytes = spec.size_bytes.saturating_add(4096);
            if let Some(content_length) = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
            {
                if content_length > max_allowed_bytes {
                    return Err(format!("{} 檔案大小異常，已中止下載", spec.name));
                }
            }
            let mut reader = response.body_mut().as_reader();
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .map_err(|error| format!("無法建立暫存檔：{error}"))?;
            let mut hasher = blake3::Hasher::new();
            let mut buf = [0u8; 64 * 1024];
            let mut downloaded = 0_u64;
            let mut last_emit = Instant::now();
            loop {
                let read = match reader.read(&mut buf) {
                    Ok(read) => read,
                    Err(error) => {
                        drop(file);
                        let _ = fs::remove_file(&tmp);
                        return Err(format!("讀取 {} 失敗：{error}", spec.name));
                    }
                };
                if read == 0 {
                    break;
                }
                downloaded = downloaded.saturating_add(read as u64);
                if downloaded > max_allowed_bytes {
                    drop(file);
                    let _ = fs::remove_file(&tmp);
                    return Err(format!("下載的 {} 超出預期大小，已中止", spec.name));
                }
                if let Err(error) = file.write_all(&buf[..read]) {
                    drop(file);
                    let _ = fs::remove_file(&tmp);
                    return Err(format!("寫入 {} 失敗：{error}", spec.name));
                }
                hasher.update(&buf[..read]);
                if last_emit.elapsed().as_millis() >= 120 {
                    last_emit = Instant::now();
                    let _ = app.emit(
                        "cadris://semantic-download-progress",
                        AiDownloadProgress {
                            model_id: spec.id.into(),
                            model_name: spec.name.into(),
                            downloaded_bytes: downloaded,
                            total_bytes: spec.size_bytes,
                            done: false,
                        },
                    );
                }
            }
            file.flush()
                .map_err(|error| format!("完成寫入 {} 失敗：{error}", spec.name))?;
            drop(file);

            let actual_hash = hasher.finalize().to_hex().to_string();
            if downloaded != spec.size_bytes || !actual_hash.eq_ignore_ascii_case(spec.blake3_hex) {
                let _ = fs::remove_file(&tmp);
                return Err(format!(
                    "{} 完整性驗證失敗（預期 {} bytes / {}，實際 {} bytes / {}）",
                    spec.name, spec.size_bytes, spec.blake3_hex, downloaded, actual_hash
                ));
            }
            fs::rename(&tmp, &target)
                .map_err(|error| format!("無法安裝 {}：{error}", spec.name))?;
            let _ = app.emit(
                "cadris://semantic-download-progress",
                AiDownloadProgress {
                    model_id: spec.id.into(),
                    model_name: spec.name.into(),
                    downloaded_bytes: spec.size_bytes,
                    total_bytes: spec.size_bytes,
                    done: true,
                },
            );
        }

        self.cleanup_legacy_clip_files();
        if let Ok(mut guard) = self.loaded.lock() {
            *guard = None;
        }
        Ok(self.status())
    }

    pub fn delete_models(&self) -> Result<SemanticModelStatus, String> {
        let _guard = self
            .download_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Ok(mut loaded) = self.loaded.lock() {
            *loaded = None;
        }
        self.invalidate_vector_cache(None);
        for spec in SEMANTIC_SPECS {
            let path = self.model_path(spec);
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|error| format!("無法刪除 {}：{error}", spec.name))?;
            }
        }
        self.cleanup_legacy_clip_files();
        Ok(self.status())
    }

    pub fn load_models(&self) -> Result<Arc<LoadedSemanticModels>, String> {
        let mut guard = self
            .loaded
            .lock()
            .map_err(|_| "無法鎖定 SigLIP 2 模型".to_string())?;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        if !SEMANTIC_SPECS
            .iter()
            .all(|spec| self.verify_installed(*spec))
        {
            return Err(
                "尚未下載或 SigLIP 2 語意模型完整性驗證失敗，請至「設定 → 離線語意搜尋」重新下載"
                    .into(),
            );
        }
        let env = ensure_ort_env()?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6))
            .unwrap_or(4);
        // INT8 dynamic-quantized SigLIP 2 runs reliably and swiftly on CPU EP across all OSes.
        let vision = Session::builder(env)
            .map_err(|error| format!("無法建立 SigLIP 2 視覺工作階段：{error}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|error| format!("無法最佳化 SigLIP 2 視覺模型：{error}"))?
            .with_intra_threads(threads)
            .map_err(|error| format!("無法設定 SigLIP 2 視覺執行緒：{error}"))?
            .commit_from_file(self.model_path(SIGLIP2_VISION_SPEC))
            .map_err(|error| format!("無法載入 SigLIP 2 視覺模型：{error}"))?;
        let text = Session::builder(env)
            .map_err(|error| format!("無法建立 SigLIP 2 文字工作階段：{error}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|error| format!("無法最佳化 SigLIP 2 文字模型：{error}"))?
            .with_intra_threads(threads)
            .map_err(|error| format!("無法設定 SigLIP 2 文字執行緒：{error}"))?
            .commit_from_file(self.model_path(SIGLIP2_TEXT_SPEC))
            .map_err(|error| format!("無法載入 SigLIP 2 文字模型：{error}"))?;
        let tokenizer = Siglip2Tokenizer::from_file(&self.model_path(SIGLIP2_TOKENIZER_SPEC))?;
        let loaded = Arc::new(LoadedSemanticModels {
            vision: Mutex::new(vision),
            text: Mutex::new(text),
            tokenizer,
        });
        *guard = Some(loaded.clone());
        Ok(loaded)
    }

    pub fn load_models_if_installed(&self) -> Option<Arc<LoadedSemanticModels>> {
        self.load_models().ok()
    }
}

fn l2_normalize(values: &[f32]) -> Vec<f32> {
    let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm <= 1e-8 || !norm.is_finite() {
        return vec![0.0; values.len()];
    }
    values.iter().map(|v| v / norm).collect()
}

pub fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub fn preprocess_siglip2_image(rgb: &image::RgbImage) -> Result<Vec<f32>, String> {
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 {
        return Err("影像尺寸無效".into());
    }
    let resized = if (w, h) == (SIGLIP2_IMAGE_SIZE, SIGLIP2_IMAGE_SIZE) {
        rgb.clone()
    } else {
        let src = fir::images::ImageRef::new(w, h, rgb.as_raw(), fir::PixelType::U8x3)
            .map_err(|error| format!("無法準備 SigLIP 2 影像：{error}"))?;
        let mut dst =
            fir::images::Image::new(SIGLIP2_IMAGE_SIZE, SIGLIP2_IMAGE_SIZE, fir::PixelType::U8x3);
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
        SEMANTIC_RESIZER
            .with(|resizer| resizer.borrow_mut().resize(&src, &mut dst, &options))
            .map_err(|error| format!("無法縮放 SigLIP 2 影像：{error}"))?;
        image::RgbImage::from_raw(SIGLIP2_IMAGE_SIZE, SIGLIP2_IMAGE_SIZE, dst.into_vec())
            .ok_or_else(|| "無法建立縮放後影像".to_string())?
    };

    let plane = (SIGLIP2_IMAGE_SIZE * SIGLIP2_IMAGE_SIZE) as usize;
    let mut tensor = vec![0.0_f32; 3 * plane];
    let raw = resized.as_raw();
    for idx in 0..plane {
        let base = idx * 3;
        tensor[idx] = raw[base] as f32 / 127.5 - 1.0;
        tensor[plane + idx] = raw[base + 1] as f32 / 127.5 - 1.0;
        tensor[2 * plane + idx] = raw[base + 2] as f32 / 127.5 - 1.0;
    }
    Ok(tensor)
}

impl LoadedSemanticModels {
    pub fn embed_preprocessed_batch(&self, batch: &[Vec<f32>]) -> Result<Vec<Vec<f32>>, String> {
        let batch_size = batch.len();
        if batch_size == 0 {
            return Ok(Vec::new());
        }
        let per_image = 3 * (SIGLIP2_IMAGE_SIZE * SIGLIP2_IMAGE_SIZE) as usize;
        let mut data = Vec::with_capacity(batch_size * per_image);
        for item in batch {
            if item.len() != per_image {
                return Err("SigLIP 2 影像張量長度異常".into());
            }
            data.extend_from_slice(item);
        }
        let input = Tensor::from_array((
            [
                batch_size,
                3,
                SIGLIP2_IMAGE_SIZE as usize,
                SIGLIP2_IMAGE_SIZE as usize,
            ],
            data,
        ))
        .map_err(|error| format!("無法建立 SigLIP 2 批次影像張量：{error}"))?;
        let mut session = self
            .vision
            .lock()
            .map_err(|_| "無法鎖定 SigLIP 2 視覺工作階段".to_string())?;
        let outputs = session
            .run(ort::inputs!["pixel_values" => input])
            .map_err(|error| format!("SigLIP 2 視覺推論失敗：{error}"))?;
        let output = outputs
            .get("pooler_output")
            .unwrap_or(&outputs[outputs.len() - 1]);
        let (_, slice) = output
            .try_extract_tensor::<f32>()
            .map_err(|error| format!("無法讀取 SigLIP 2 影像向量：{error}"))?;
        if slice.len() != batch_size * SIGLIP2_EMBEDDING_DIM {
            return Err(format!(
                "SigLIP 2 影像向量維度不符（預期 {}，實際 {}）",
                batch_size * SIGLIP2_EMBEDDING_DIM,
                slice.len()
            ));
        }
        Ok(slice
            .as_chunks::<SIGLIP2_EMBEDDING_DIM>()
            .0
            .iter()
            .map(|row| l2_normalize(row))
            .collect())
    }

    pub fn embed_text(&self, query: &str) -> Result<Vec<f32>, String> {
        let ids = self.tokenizer.encode(query)?;
        let seq_len = ids.len();
        let input = Tensor::from_array(([1_usize, seq_len], ids))
            .map_err(|error| format!("無法建立 SigLIP 2 文字張量：{error}"))?;
        let mut session = self
            .text
            .lock()
            .map_err(|_| "無法鎖定 SigLIP 2 文字工作階段".to_string())?;
        let outputs = session
            .run(ort::inputs!["input_ids" => input])
            .map_err(|error| format!("SigLIP 2 文字推論失敗：{error}"))?;
        let output = outputs
            .get("pooler_output")
            .unwrap_or(&outputs[outputs.len() - 1]);
        let (_, slice) = output
            .try_extract_tensor::<f32>()
            .map_err(|error| format!("無法讀取 SigLIP 2 文字向量：{error}"))?;
        if slice.len() != SIGLIP2_EMBEDDING_DIM {
            return Err(format!(
                "SigLIP 2 文字向量維度不符（預期 {}，實際 {}）",
                SIGLIP2_EMBEDDING_DIM,
                slice.len()
            ));
        }
        Ok(l2_normalize(slice))
    }
}

fn load_rgb_for_semantic(
    root: &Path,
    relative_path: &str,
    original: &Path,
) -> Option<(
    crate::core::image_budget::ImagePermit<'static>,
    image::RgbImage,
)> {
    let source = if let Ok(metadata) = fs::metadata(original) {
        let size = metadata.len();
        let mtime = modified_at(&metadata);
        [
            (ThumbnailVariant::Grid, "balanced"),
            (ThumbnailVariant::Grid, "speed"),
            (ThumbnailVariant::Grid, "quality"),
            (ThumbnailVariant::Detail, "balanced"),
        ]
        .into_iter()
        .map(|(variant, profile)| {
            thumbnail_path(root, relative_path, size, mtime, variant, profile)
        })
        .find(|candidate| valid_thumbnail_cache(candidate))
        .unwrap_or_else(|| original.to_path_buf())
    } else {
        original.to_path_buf()
    };

    let (permit, decoded) = image::ImageReader::open(&source)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.into_decoder().ok())
        .and_then(|mut decoder| {
            let orientation = decoder
                .orientation()
                .unwrap_or(image::metadata::Orientation::NoTransforms);
            crate::core::image_budget::decode(decoder, orientation)
        })
        .or_else(|| {
            let embedded = extract_embedded_jpeg_preview(original, 224, Some(512))?;
            let reader = image::ImageReader::new(Cursor::new(embedded))
                .with_guessed_format()
                .ok()?;
            let mut decoder = reader.into_decoder().ok()?;
            let orientation = match decoder
                .orientation()
                .unwrap_or(image::metadata::Orientation::NoTransforms)
            {
                image::metadata::Orientation::NoTransforms => read_raw_exif_orientation(original)
                    .unwrap_or(image::metadata::Orientation::NoTransforms),
                other => other,
            };
            crate::core::image_budget::decode(decoder, orientation)
        })?;
    Some((permit, decoded.into_rgb8()))
}

struct PreparedSemanticInput {
    relative_path: String,
    size: u64,
    modified_at: u64,
    tensor: Option<Vec<f32>>,
}

pub fn index_library_semantics(
    root: &Path,
    relative_paths: Vec<String>,
    semantic_state: &SemanticState,
    db: &DbState,
    app: Option<&tauri::AppHandle>,
) -> Result<SemanticIndexResult, String> {
    let models = semantic_state.load_models()?;
    let paths = if relative_paths.is_empty() {
        db.with_manifest(root, |connection, _| {
            Ok(read_indexed_photos(connection)?
                .into_keys()
                .collect::<Vec<_>>())
        })?
    } else {
        unique_library_paths(root, relative_paths)?
    };
    let total = paths.len();
    let existing = db.with_manifest(root, |connection, _| {
        semantic_file_versions(connection, SEMANTIC_MODEL_SIGNATURE, SIGLIP2_EMBEDDING_DIM)
    })?;
    let root_display = root.to_string_lossy().into_owned();

    let mut pending_items: Vec<(String, PathBuf, u64, u64)> = Vec::new();
    let mut valid_indexed = 0_usize;
    let mut processed = 0_usize;

    for relative_path in paths {
        let Ok(original) = library_photo_path(root, &relative_path) else {
            processed += 1;
            continue;
        };
        let Ok(meta) = fs::metadata(&original) else {
            processed += 1;
            continue;
        };
        let size = meta.len();
        let mtime = modified_at(&meta);
        if existing.get(&relative_path) == Some(&(size, mtime)) {
            valid_indexed += 1;
            processed += 1;
        } else {
            pending_items.push((relative_path, original, size, mtime));
        }
    }

    if let Some(handle) = app {
        let _ = handle.emit(
            "cadris://semantic-index-progress",
            SemanticIndexProgress {
                root: root_display.clone(),
                processed: processed.min(total),
                total,
                indexed: valid_indexed,
                done: total == 0 || pending_items.is_empty(),
            },
        );
    }

    let mut newly_computed = 0_usize;
    if !pending_items.is_empty() {
        let (tx, rx) = mpsc::sync_channel::<PreparedSemanticInput>(SEMANTIC_BATCH_SIZE * 3);
        let root_owned = root.to_path_buf();
        let decode_threads = worker_count(4);

        let producer = std::thread::spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(decode_threads)
                .thread_name(|index| format!("cadris-sem-dec-{index}"))
                .build();
            let run = || {
                pending_items.into_par_iter().for_each_with(
                    tx,
                    |sender, (relative_path, original, size, mtime)| {
                        let tensor = load_rgb_for_semantic(&root_owned, &relative_path, &original)
                            .and_then(|(_permit, rgb)| preprocess_siglip2_image(&rgb).ok());
                        let _ = sender.send(PreparedSemanticInput {
                            relative_path,
                            size,
                            modified_at: mtime,
                            tensor,
                        });
                    },
                );
            };
            if let Ok(pool) = pool {
                pool.install(run);
            } else {
                run();
            }
        });

        let mut pending_meta: Vec<(String, u64, u64)> = Vec::with_capacity(SEMANTIC_BATCH_SIZE);
        let mut pending_tensors: Vec<Vec<f32>> = Vec::with_capacity(SEMANTIC_BATCH_SIZE);
        let mut db_batch: Vec<CachedSemanticEmbedding> = Vec::with_capacity(32);
        let mut last_emit = Instant::now();

        let flush_inference = |pending_meta: &mut Vec<(String, u64, u64)>,
                               pending_tensors: &mut Vec<Vec<f32>>,
                               db_batch: &mut Vec<CachedSemanticEmbedding>,
                               newly_computed: &mut usize,
                               valid_indexed: &mut usize| {
            if pending_tensors.is_empty() {
                return;
            }
            let embeddings = match models.embed_preprocessed_batch(pending_tensors) {
                Ok(batch) => batch,
                Err(_) => {
                    // Graceful single-item fallback if a specific EP rejects dynamic batching.
                    let mut out = Vec::with_capacity(pending_tensors.len());
                    for tensor in pending_tensors.iter() {
                        if let Ok(mut single) =
                            models.embed_preprocessed_batch(std::slice::from_ref(tensor))
                        {
                            if let Some(vec) = single.pop() {
                                out.push(vec);
                            }
                        }
                    }
                    out
                }
            };
            if embeddings.len() == pending_meta.len() {
                for ((relative_path, size, mtime), embedding) in
                    pending_meta.drain(..).zip(embeddings)
                {
                    db_batch.push(CachedSemanticEmbedding {
                        relative_path,
                        size,
                        modified_at: mtime,
                        model_signature: SEMANTIC_MODEL_SIGNATURE.into(),
                        embedding,
                    });
                    *newly_computed += 1;
                    *valid_indexed += 1;
                }
            } else {
                pending_meta.clear();
            }
            pending_tensors.clear();
        };

        for item in rx {
            processed += 1;
            if let Some(tensor) = item.tensor {
                pending_meta.push((item.relative_path, item.size, item.modified_at));
                pending_tensors.push(tensor);
                if pending_tensors.len() >= SEMANTIC_BATCH_SIZE {
                    flush_inference(
                        &mut pending_meta,
                        &mut pending_tensors,
                        &mut db_batch,
                        &mut newly_computed,
                        &mut valid_indexed,
                    );
                }
            }
            if db_batch.len() >= 24 {
                let pending_db = std::mem::take(&mut db_batch);
                let _ = db.with_manifest(root, |connection, _| {
                    upsert_semantic_embeddings(connection, &pending_db)
                });
            }
            if let Some(handle) = app {
                if processed >= total || last_emit.elapsed().as_millis() >= 120 {
                    last_emit = Instant::now();
                    let _ = handle.emit(
                        "cadris://semantic-index-progress",
                        SemanticIndexProgress {
                            root: root_display.clone(),
                            processed: processed.min(total),
                            total,
                            indexed: valid_indexed,
                            done: false,
                        },
                    );
                }
            }
        }

        let _ = producer.join();
        flush_inference(
            &mut pending_meta,
            &mut pending_tensors,
            &mut db_batch,
            &mut newly_computed,
            &mut valid_indexed,
        );
        if !db_batch.is_empty() {
            db.with_manifest(root, |connection, _| {
                upsert_semantic_embeddings(connection, &db_batch)
            })?;
        }
        if newly_computed > 0 {
            semantic_state.invalidate_vector_cache(Some(root));
        }
    }

    if let Some(handle) = app {
        let _ = handle.emit(
            "cadris://semantic-index-progress",
            SemanticIndexProgress {
                root: root_display,
                processed: total,
                total,
                indexed: valid_indexed,
                done: true,
            },
        );
    }

    Ok(SemanticIndexResult {
        total_photos: total,
        indexed_count: valid_indexed,
        newly_computed,
    })
}

// Libraries larger than the in-memory matrix are searched in bounded space.
// Periodically retain only the current top k. All valid rows still participate.
fn rank_streamed(
    conn: &rusqlite::Connection,
    query: &[f32],
    limit: usize,
    floor: f32,
    exclude: Option<&str>,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let limit = limit.clamp(1, 500);
    let mut hits = Vec::with_capacity(2 * limit);
    let order = |a: &SemanticSearchMatch, b: &SemanticSearchMatch| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    };
    super::db::visit_semantic_embeddings(
        conn,
        SEMANTIC_MODEL_SIGNATURE,
        query.len(),
        |path, v| {
            let score = dot_product(query, v);
            if score.is_finite() && score >= floor && exclude != Some(path.as_str()) {
                hits.push(SemanticSearchMatch {
                    relative_path: path,
                    score,
                });
                if hits.len() >= 2 * limit {
                    hits.select_nth_unstable_by(limit, order);
                    hits.truncate(limit);
                }
            }
        },
    )?;
    hits.sort_unstable_by(order);
    hits.truncate(limit);
    Ok(hits)
}

pub fn search_library_semantics(
    root: &Path,
    query: &str,
    limit: usize,
    semantic_state: &SemanticState,
    db: &DbState,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let models = semantic_state.load_models()?;
    let query_vec = models.embed_text(trimmed)?;
    if library_semantic_index_count(root, db)? > super::db::MAX_VECTOR_INDEX_ENTRIES {
        return db.with_manifest(root, |conn, _| {
            rank_streamed(conn, &query_vec, limit, SIGLIP2_MIN_TEXT_SCORE, None)
        });
    }
    let index = semantic_state.load_vector_index(root, db)?;
    Ok(index.rank_query(&query_vec, limit, SIGLIP2_MIN_TEXT_SCORE, None))
}

pub fn find_similar_library_photos(
    root: &Path,
    target_relative_path: &str,
    limit: usize,
    min_similarity: Option<f32>,
    semantic_state: &SemanticState,
    db: &DbState,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let raw_floor = min_similarity.unwrap_or(0.55);
    let floor = if raw_floor.is_finite() {
        raw_floor.clamp(0.0, 0.99)
    } else {
        0.55
    };
    if library_semantic_index_count(root, db)? > super::db::MAX_VECTOR_INDEX_ENTRIES {
        return db.with_manifest(root, |conn, _| {
            let mut query = None;
            super::db::visit_semantic_embeddings(
                conn,
                SEMANTIC_MODEL_SIGNATURE,
                SIGLIP2_EMBEDDING_DIM,
                |path, v| {
                    if path == target_relative_path {
                        query = Some(v.to_vec())
                    }
                },
            )?;
            rank_streamed(
                conn,
                &query.ok_or("此照片尚未建立語意向量")?,
                limit,
                floor,
                Some(target_relative_path),
            )
        });
    }
    let index = semantic_state.load_vector_index(root, db)?;
    index
        .find_similar(target_relative_path, limit, floor)
        .ok_or_else(|| "此照片尚未建立語意向量，請先執行語意索引".into())
}

pub fn cluster_library_visual_similarity(
    root: &Path,
    threshold: f32,
    semantic_state: &SemanticState,
    db: &DbState,
) -> Result<Vec<VisualSimilarityCluster>, String> {
    let index = semantic_state.load_vector_index(root, db)?;
    Ok(index.cluster_by_threshold(threshold))
}

/// Zero-shot offline auto-tagging using the already-loaded SigLIP 2 text encoder and
/// in-memory `LibraryVectorIndex` (Rayon parallel dot products in milliseconds).
pub fn suggest_semantic_tags_for_photos(
    root: &Path,
    relative_paths: Vec<String>,
    vocabulary: Vec<String>,
    threshold: Option<f32>,
    max_tags: Option<usize>,
    semantic_state: &SemanticState,
    db: &DbState,
) -> Result<Vec<SemanticTagSuggestion>, String> {
    let mut clean_vocab: Vec<String> = Vec::new();
    for raw in vocabulary {
        let cleaned: String = raw
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(64)
            .collect();
        if !cleaned.is_empty()
            && !clean_vocab
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&cleaned))
        {
            clean_vocab.push(cleaned);
            if clean_vocab.len() >= 128 {
                break;
            }
        }
    }
    if clean_vocab.is_empty() || relative_paths.is_empty() {
        return Ok(Vec::new());
    }
    let relative_paths: Vec<String> = relative_paths
        .into_iter()
        .take(crate::core::db::MAX_VECTOR_INDEX_ENTRIES)
        .collect();
    let raw_threshold = threshold.unwrap_or(0.09);
    let min_score = if raw_threshold.is_finite() {
        raw_threshold.clamp(0.02, 0.95)
    } else {
        0.09
    };
    let cap = max_tags.unwrap_or(5).clamp(1, 16);

    let models = semantic_state.load_models()?;
    let mut tag_vectors: Vec<(String, Vec<f32>)> = Vec::with_capacity(clean_vocab.len());
    for label in clean_vocab {
        if let Ok(vec) = models.embed_text(&label) {
            tag_vectors.push((label, vec));
        }
    }
    if tag_vectors.is_empty() {
        return Ok(Vec::new());
    }

    let index = semantic_state.load_vector_index(root, db)?;
    let dim = index.dimensions;
    let results: Vec<SemanticTagSuggestion> = relative_paths
        .into_par_iter()
        .filter_map(|path| {
            let &idx = index.path_to_idx.get(&path)?;
            let start = idx * dim;
            let image_vec = index.matrix.get(start..start + dim)?;
            let mut scored: Vec<(&str, f32)> = tag_vectors
                .iter()
                .filter_map(|(label, tvec)| {
                    if tvec.len() != dim {
                        return None;
                    }
                    let score: f32 = image_vec
                        .iter()
                        .zip(tvec.iter())
                        .map(|(&a, &b)| a * b)
                        .sum();
                    (score.is_finite() && score >= min_score).then_some((label.as_str(), score))
                })
                .collect();
            if scored.is_empty() {
                return None;
            }
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            scored.truncate(cap);
            Some(SemanticTagSuggestion {
                relative_path: path,
                tags: scored
                    .into_iter()
                    .map(|(label, _)| label.to_string())
                    .collect(),
            })
        })
        .collect();
    Ok(results)
}

#[cfg(test)]
pub(crate) fn rank_embeddings(
    connection: &rusqlite::Connection,
    query: &[f32],
    limit: usize,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let (paths, matrix) =
        load_semantic_embeddings(connection, SEMANTIC_MODEL_SIGNATURE, query.len())?;
    let index = LibraryVectorIndex::from_rows(PathBuf::new(), query.len(), paths, matrix);
    Ok(index.rank_query(query, limit, SIGLIP2_MIN_TEXT_SCORE, None))
}

pub fn library_semantic_index_count(root: &Path, db: &DbState) -> Result<usize, String> {
    db.with_manifest(root, |connection, _| {
        count_semantic_embeddings(connection, SEMANTIC_MODEL_SIGNATURE)
    })
}

pub fn library_legacy_semantic_index_count(root: &Path, db: &DbState) -> Result<usize, String> {
    db.with_manifest(root, |connection, _| {
        count_legacy_semantic_embeddings(connection, SEMANTIC_MODEL_SIGNATURE)
    })
}

#[test]
fn vector_cache_observes_deletion_and_same_path_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let state = SemanticState::new(root.join("models"));
    let db = DbState::default();
    let task = db.begin_scan(root).unwrap();
    task.with_manifest(root, |conn, _| {
        conn.execute(
            "INSERT INTO ai_semantic_embeddings VALUES('before.jpg',1,1,?1,?2,1)",
            rusqlite::params![
                SEMANTIC_MODEL_SIGNATURE,
                vec![1u8; SIGLIP2_EMBEDDING_DIM * 2]
            ],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    assert_eq!(state.load_vector_index(root, &task).unwrap().paths.len(), 1);
    task.with_manifest(root, |conn, _| {
        conn.execute("DELETE FROM ai_semantic_embeddings", [])
            .unwrap();
        Ok(())
    })
    .unwrap();
    let empty = state.load_vector_index(root, &task).unwrap();
    assert!(empty.is_empty());
    drop(task);
    db.close_library(root, || Ok(())).unwrap();
    let next = db.begin_scan(root).unwrap();
    assert!(!Arc::ptr_eq(
        &empty,
        &state.load_vector_index(root, &next).unwrap()
    ));
}

#[test]
fn semantic_stream_search_includes_the_last_row_beyond_matrix_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = crate::core::db::open_manifest(tmp.path()).unwrap();
    conn.execute("WITH RECURSIVE rows(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM rows WHERE i<100001)
 INSERT INTO ai_semantic_embeddings SELECT printf('%06d.jpg',i),1,1,?1,CASE WHEN i=100001 THEN X'003c0000' ELSE X'0000003c' END,1 FROM rows",[SEMANTIC_MODEL_SIGNATURE]).unwrap();
    let hits = rank_streamed(&conn, &[1.0, 0.0], 1, 0., None).unwrap();
    assert_eq!(hits[0].relative_path, "100001.jpg");
}
