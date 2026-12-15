use crate::{
    core::{
        ai::{build_download_agent, ensure_ort_env, file_blake3_hex},
        db::{
            count_semantic_embeddings, read_indexed_photos, semantic_file_versions,
            upsert_semantic_embeddings, visit_semantic_embeddings, CachedSemanticEmbedding,
            DbState,
        },
        paths::{library_photo_path, modified_at, unique_library_paths},
        thumbnails::{
            extract_embedded_jpeg_preview, read_raw_exif_orientation, thumbnail_path,
            valid_thumbnail_cache,
        },
    },
    models::{
        AiDownloadProgress, AiModelInfo, SemanticIndexProgress, SemanticIndexResult,
        SemanticModelStatus, SemanticSearchMatch, ThumbnailVariant,
    },
};
use fast_image_resize as fir;
use image::ImageDecoder;
use ort::{
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};
use tauri::Emitter;

thread_local! {
    static SEMANTIC_RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}

const CLIP_IMAGE_SIZE: u32 = 224;
const CLIP_MAX_TOKENS: usize = 77;
const CLIP_BOS_TOKEN: i64 = 49_406;
const CLIP_EOS_TOKEN: i64 = 49_407;
const CLIP_MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
const CLIP_STD: [f32; 3] = [0.268_629_54, 0.261_302_6, 0.275_777_1];
pub const SEMANTIC_MODEL_SIGNATURE: &str = "clip-vit-b32-int8-v1";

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

const CLIP_VISION_SPEC: SemanticSpec = SemanticSpec {
    id: "clip-vision-int8",
    file_name: "clip_vit_b32_vision_int8.onnx",
    name: "CLIP ViT-B/32 視覺編碼器（INT8）",
    description: "將每張照片轉換為 512 維本機語意向量並快取於圖庫 SQLite（MIT 授權）",
    url: "https://huggingface.co/Xenova/clip-vit-base-patch32/resolve/6b7c523703ae26e39be4b03774966f8571c7f523/onnx/vision_model_int8.onnx",
    size_bytes: 88_648_877,
    blake3_hex: "124aafa8a57cd8f7dbe4714aaed642adf47539a960a65397f036f32207ddb3b7",
};

const CLIP_TEXT_SPEC: SemanticSpec = SemanticSpec {
    id: "clip-text-int8",
    file_name: "clip_vit_b32_text_int8.onnx",
    name: "CLIP ViT-B/32 文字編碼器（INT8）",
    description: "將自然語言搜尋詞轉換為 512 維向量，毫秒內比對全圖庫照片語意",
    url: "https://huggingface.co/Xenova/clip-vit-base-patch32/resolve/6b7c523703ae26e39be4b03774966f8571c7f523/onnx/text_model_int8.onnx",
    size_bytes: 64_070_791,
    blake3_hex: "284baec104d1ff19d92496cb382f9ad1854eb8837bb1507ded4a3b12768ed9f7",
};

const CLIP_TOKENIZER_SPEC: SemanticSpec = SemanticSpec {
    id: "clip-tokenizer",
    file_name: "clip_tokenizer.json",
    name: "CLIP BPE 詞彙表",
    description: "OpenAI CLIP Byte-Level BPE 斷詞字典（49,408 詞彙）",
    url: "https://huggingface.co/Xenova/clip-vit-base-patch32/resolve/6b7c523703ae26e39be4b03774966f8571c7f523/tokenizer.json",
    size_bytes: 2_224_119,
    blake3_hex: "fce83ce4401d6659642c31e4d7f78b926b83e5f8f091be7f827c32f580d44712",
};

const SEMANTIC_SPECS: [SemanticSpec; 3] = [CLIP_VISION_SPEC, CLIP_TEXT_SPEC, CLIP_TOKENIZER_SPEC];

#[derive(serde::Deserialize)]
struct RawTokenizerFile {
    model: RawTokenizerModel,
}

#[derive(serde::Deserialize)]
struct RawTokenizerModel {
    vocab: HashMap<String, i64>,
    merges: Vec<String>,
}

pub struct ClipTokenizer {
    vocab: HashMap<String, i64>,
    bpe_ranks: HashMap<(String, String), usize>,
    byte_encoder: [char; 256],
}

impl ClipTokenizer {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw =
            fs::read_to_string(path).map_err(|error| format!("無法讀取 CLIP 詞彙表：{error}"))?;
        let parsed: RawTokenizerFile =
            serde_json::from_str(&raw).map_err(|error| format!("無法解析 CLIP 詞彙表：{error}"))?;
        let mut bpe_ranks = HashMap::with_capacity(parsed.model.merges.len());
        for (rank, line) in parsed.model.merges.into_iter().enumerate() {
            if let Some((left, right)) = line.split_once(' ') {
                bpe_ranks.insert((left.to_string(), right.to_string()), rank);
            }
        }
        Ok(Self {
            vocab: parsed.model.vocab,
            bpe_ranks,
            byte_encoder: build_gpt2_byte_encoder(),
        })
    }

    fn bpe_word(&self, raw_word: &str) -> Vec<String> {
        let mut symbols: Vec<String> = raw_word
            .as_bytes()
            .iter()
            .map(|&byte| self.byte_encoder[byte as usize].to_string())
            .collect();
        if let Some(last) = symbols.last_mut() {
            last.push_str("</w>");
        } else {
            return Vec::new();
        }
        if symbols.len() <= 1 {
            return symbols;
        }
        loop {
            let mut best_rank = usize::MAX;
            let mut best_pair: Option<(String, String)> = None;
            for pair in symbols.windows(2) {
                let key = (pair[0].clone(), pair[1].clone());
                if let Some(&rank) = self.bpe_ranks.get(&key) {
                    if rank < best_rank {
                        best_rank = rank;
                        best_pair = Some(key);
                    }
                }
            }
            let Some((first, second)) = best_pair else {
                break;
            };
            let mut merged = Vec::with_capacity(symbols.len());
            let mut i = 0;
            while i < symbols.len() {
                if i + 1 < symbols.len() && symbols[i] == first && symbols[i + 1] == second {
                    let mut combined = String::with_capacity(first.len() + second.len());
                    combined.push_str(&first);
                    combined.push_str(&second);
                    merged.push(combined);
                    i += 2;
                } else {
                    merged.push(symbols[i].clone());
                    i += 1;
                }
            }
            symbols = merged;
            if symbols.len() <= 1 {
                break;
            }
        }
        symbols
    }

    pub fn encode(&self, text: &str) -> Vec<i64> {
        let lowered = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let words = pretokenize_clip(&lowered);
        let mut ids = Vec::with_capacity(CLIP_MAX_TOKENS);
        ids.push(CLIP_BOS_TOKEN);
        for word in words {
            for piece in self.bpe_word(&word) {
                if ids.len() >= CLIP_MAX_TOKENS - 1 {
                    break;
                }
                let id = self.vocab.get(&piece).copied().unwrap_or(CLIP_EOS_TOKEN);
                ids.push(id);
            }
            if ids.len() >= CLIP_MAX_TOKENS - 1 {
                break;
            }
        }
        ids.push(CLIP_EOS_TOKEN);
        ids
    }
}

fn build_gpt2_byte_encoder() -> [char; 256] {
    let mut table = ['\0'; 256];
    let mut is_direct = [false; 256];
    for byte in (b'!'..=b'~')
        .chain(0xA1_u8..=0xAC_u8)
        .chain(0xAE_u8..=0xFF_u8)
    {
        is_direct[byte as usize] = true;
        table[byte as usize] = char::from(byte);
    }
    let mut extra = 0_u32;
    for byte in 0_u16..=255 {
        if !is_direct[byte as usize] {
            table[byte as usize] = char::from_u32(256 + extra).unwrap_or(' ');
            extra += 1;
        }
    }
    table
}

fn pretokenize_clip(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        // Contractions: 's, 't, 're, 've, 'm, 'll, 'd
        if ch == '\'' {
            let rest: String = chars[i..chars.len().min(i + 3)].iter().collect();
            let matched = ["'re", "'ve", "'ll", "'s", "'t", "'m", "'d"]
                .iter()
                .find(|suffix| rest.starts_with(**suffix));
            if let Some(suffix) = matched {
                tokens.push((*suffix).to_string());
                i += suffix.chars().count();
                continue;
            }
        }
        if ch.is_alphabetic() {
            let start = i;
            i += 1;
            while i < chars.len() && chars[i].is_alphabetic() {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else if ch.is_numeric() {
            tokens.push(ch.to_string());
            i += 1;
        } else {
            let start = i;
            i += 1;
            while i < chars.len()
                && !chars[i].is_whitespace()
                && !chars[i].is_alphabetic()
                && !chars[i].is_numeric()
            {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        }
    }
    tokens
}

/// Expand common Traditional/Simplified Chinese photography query terms into English CLIP concepts
/// while preserving any English words already entered by the user.
pub fn expand_semantic_query(raw: &str) -> String {
    const GLOSSARY: &[(&str, &str)] = &[
        ("夕陽", "sunset golden hour warm light"),
        ("日落", "sunset golden hour"),
        ("日出", "sunrise dawn"),
        ("海邊", "beach ocean sea coast"),
        ("海灘", "beach sand ocean"),
        ("大海", "ocean sea waves"),
        ("人像", "portrait person"),
        ("人物", "person people portrait"),
        ("微笑", "smiling happy person"),
        ("笑臉", "smiling happy face"),
        ("特寫", "close up portrait macro"),
        ("合照", "group photo people together"),
        ("婚禮", "wedding bride groom"),
        ("新娘", "bride wedding dress"),
        ("兒童", "child kid"),
        ("小孩", "child kid"),
        ("夜景", "night city lights evening"),
        ("夜晚", "night dark lights"),
        ("街拍", "street photography urban city"),
        ("城市", "city skyline buildings urban"),
        ("建築", "architecture building"),
        ("逆光", "backlit silhouette golden light"),
        ("剪影", "silhouette backlit"),
        ("黑白", "black and white monochrome"),
        ("風景", "landscape scenery nature"),
        ("山景", "mountain landscape peak"),
        ("山脈", "mountains landscape"),
        ("森林", "forest woods trees"),
        ("樹木", "trees forest nature"),
        ("花朵", "flowers blossom floral"),
        ("櫻花", "cherry blossom pink flowers"),
        ("雪景", "snow winter white landscape"),
        ("雨天", "rain rainy wet street"),
        ("貓咪", "cat kitten"),
        ("小貓", "cat kitten"),
        ("貓", "cat"),
        ("狗狗", "dog puppy"),
        ("小狗", "dog puppy"),
        ("狗", "dog"),
        ("寵物", "pet animal"),
        ("鳥類", "bird wildlife"),
        ("美食", "food meal dish"),
        ("食物", "food dish"),
        ("咖啡", "coffee cup cafe"),
        ("甜點", "dessert cake pastry"),
        ("室內", "indoor interior room"),
        ("戶外", "outdoor nature outside"),
        ("汽車", "car vehicle automobile"),
        ("星空", "night sky stars milky way"),
        ("雲海", "clouds sky mountains"),
        ("藍天", "blue sky clouds"),
        ("湖泊", "lake water reflection"),
        ("瀑布", "waterfall river nature"),
    ];

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut additions: Vec<&'static str> = Vec::new();
    for &(zh, en) in GLOSSARY {
        if trimmed.contains(zh) {
            additions.push(en);
        }
    }
    if additions.is_empty() {
        return format!("a photo of {trimmed}");
    }
    // Keep ASCII/English words from user input alongside expanded concepts
    let ascii_words: String = trimmed
        .split_whitespace()
        .filter(|part| part.is_ascii())
        .collect::<Vec<_>>()
        .join(" ");
    if ascii_words.is_empty() {
        format!("a photo of {}", additions.join(", "))
    } else {
        format!("a photo of {ascii_words}, {}", additions.join(", "))
    }
}

pub struct LoadedSemanticModels {
    vision: Mutex<Session>,
    text: Mutex<Session>,
    tokenizer: ClipTokenizer,
}

#[derive(Clone)]
pub struct SemanticState {
    models_dir: PathBuf,
    loaded: Arc<Mutex<Option<Arc<LoadedSemanticModels>>>>,
    download_lock: Arc<Mutex<()>>,
}

impl SemanticState {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            loaded: Arc::new(Mutex::new(None)),
            download_lock: Arc::new(Mutex::new(())),
        }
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
        for spec in SEMANTIC_SPECS {
            let path = self.model_path(spec);
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|error| format!("無法刪除 {}：{error}", spec.name))?;
            }
        }
        Ok(self.status())
    }

    pub fn load_models(&self) -> Result<Arc<LoadedSemanticModels>, String> {
        let mut guard = self
            .loaded
            .lock()
            .map_err(|_| "無法鎖定 CLIP 模型".to_string())?;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        if !SEMANTIC_SPECS
            .iter()
            .all(|spec| self.verify_installed(*spec))
        {
            return Err(
                "尚未下載或語意搜尋模型完整性驗證失敗，請至「設定 → 離線語意搜尋」重新下載".into(),
            );
        }
        let env = ensure_ort_env()?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6))
            .unwrap_or(4);
        // INT8 dynamic-quantized CLIP runs reliably and swiftly on CPU EP across all OSes.
        let vision = Session::builder(env)
            .map_err(|error| format!("無法建立 CLIP 視覺工作階段：{error}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|error| format!("無法最佳化 CLIP 視覺模型：{error}"))?
            .with_intra_threads(threads)
            .map_err(|error| format!("無法設定 CLIP 視覺執行緒：{error}"))?
            .commit_from_file(self.model_path(CLIP_VISION_SPEC))
            .map_err(|error| format!("無法載入 CLIP 視覺模型：{error}"))?;
        let text = Session::builder(env)
            .map_err(|error| format!("無法建立 CLIP 文字工作階段：{error}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|error| format!("無法最佳化 CLIP 文字模型：{error}"))?
            .with_intra_threads(threads)
            .map_err(|error| format!("無法設定 CLIP 文字執行緒：{error}"))?
            .commit_from_file(self.model_path(CLIP_TEXT_SPEC))
            .map_err(|error| format!("無法載入 CLIP 文字模型：{error}"))?;
        let tokenizer = ClipTokenizer::from_file(&self.model_path(CLIP_TOKENIZER_SPEC))?;
        let loaded = Arc::new(LoadedSemanticModels {
            vision: Mutex::new(vision),
            text: Mutex::new(text),
            tokenizer,
        });
        *guard = Some(loaded.clone());
        Ok(loaded)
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

fn preprocess_clip_image(rgb: &image::RgbImage) -> Result<Vec<f32>, String> {
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 {
        return Err("影像尺寸無效".into());
    }
    let scale = CLIP_IMAGE_SIZE as f64 / w.min(h) as f64;
    let resized_w = ((w as f64 * scale).round() as u32).max(CLIP_IMAGE_SIZE);
    let resized_h = ((h as f64 * scale).round() as u32).max(CLIP_IMAGE_SIZE);

    // An extreme panorama can otherwise expand to a multi-gigabyte intermediate.
    if u64::from(resized_w) * u64::from(resized_h) > 16 * 1024 * 1024 {
        return Err("影像比例超出語意分析範圍".into());
    }
    let resized = if (resized_w, resized_h) == (w, h) {
        rgb.clone()
    } else {
        let src = fir::images::ImageRef::new(w, h, rgb.as_raw(), fir::PixelType::U8x3)
            .map_err(|error| format!("無法準備 CLIP 影像：{error}"))?;
        let mut dst = fir::images::Image::new(resized_w, resized_h, fir::PixelType::U8x3);
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::CatmullRom));
        SEMANTIC_RESIZER
            .with(|resizer| resizer.borrow_mut().resize(&src, &mut dst, &options))
            .map_err(|error| format!("無法縮放 CLIP 影像：{error}"))?;
        image::RgbImage::from_raw(resized_w, resized_h, dst.into_vec())
            .ok_or_else(|| "無法建立縮放後影像".to_string())?
    };

    let crop_x = (resized_w - CLIP_IMAGE_SIZE) / 2;
    let crop_y = (resized_h - CLIP_IMAGE_SIZE) / 2;
    let plane = (CLIP_IMAGE_SIZE * CLIP_IMAGE_SIZE) as usize;
    let mut tensor = vec![0.0_f32; 3 * plane];
    for y in 0..CLIP_IMAGE_SIZE {
        for x in 0..CLIP_IMAGE_SIZE {
            let px = resized.get_pixel(crop_x + x, crop_y + y);
            let idx = (y * CLIP_IMAGE_SIZE + x) as usize;
            tensor[idx] = (px[0] as f32 / 255.0 - CLIP_MEAN[0]) / CLIP_STD[0];
            tensor[plane + idx] = (px[1] as f32 / 255.0 - CLIP_MEAN[1]) / CLIP_STD[1];
            tensor[2 * plane + idx] = (px[2] as f32 / 255.0 - CLIP_MEAN[2]) / CLIP_STD[2];
        }
    }
    Ok(tensor)
}

impl LoadedSemanticModels {
    pub fn embed_image(&self, rgb: &image::RgbImage) -> Result<Vec<f32>, String> {
        let data = preprocess_clip_image(rgb)?;
        let input = Tensor::from_array((
            [
                1_usize,
                3,
                CLIP_IMAGE_SIZE as usize,
                CLIP_IMAGE_SIZE as usize,
            ],
            data,
        ))
        .map_err(|error| format!("無法建立 CLIP 影像張量：{error}"))?;
        let mut session = self
            .vision
            .lock()
            .map_err(|_| "無法鎖定 CLIP 視覺工作階段".to_string())?;
        let outputs = session
            .run(ort::inputs!["pixel_values" => input])
            .map_err(|error| format!("CLIP 視覺推論失敗：{error}"))?;
        let (_, slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|error| format!("無法讀取 CLIP 影像向量：{error}"))?;
        Ok(l2_normalize(slice))
    }

    pub fn embed_text(&self, query: &str) -> Result<Vec<f32>, String> {
        let expanded = expand_semantic_query(query);
        let ids = self.tokenizer.encode(&expanded);
        let seq_len = ids.len();
        let input = Tensor::from_array(([1_usize, seq_len], ids))
            .map_err(|error| format!("無法建立 CLIP 文字張量：{error}"))?;
        let mut session = self
            .text
            .lock()
            .map_err(|_| "無法鎖定 CLIP 文字工作階段".to_string())?;
        let outputs = session
            .run(ort::inputs!["input_ids" => input])
            .map_err(|error| format!("CLIP 文字推論失敗：{error}"))?;
        let (_, slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|error| format!("無法讀取 CLIP 文字向量：{error}"))?;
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
        semantic_file_versions(connection, SEMANTIC_MODEL_SIGNATURE, 512)
    })?;
    let root_display = root.to_string_lossy().into_owned();

    let mut newly_computed = 0_usize;
    let mut valid_indexed = 0_usize;
    let mut batch: Vec<CachedSemanticEmbedding> = Vec::new();
    let mut last_emit = Instant::now();

    for (idx, relative_path) in paths.iter().enumerate() {
        let Ok(original) = library_photo_path(root, relative_path) else {
            continue;
        };
        let Ok(meta) = fs::metadata(&original) else {
            continue;
        };
        let size = meta.len();
        let mtime = modified_at(&meta);
        if existing.get(relative_path) == Some(&(size, mtime)) {
            valid_indexed += 1;
        } else if let Some((_permit, rgb)) = load_rgb_for_semantic(root, relative_path, &original) {
            if let Ok(embedding) = models.embed_image(&rgb) {
                batch.push(CachedSemanticEmbedding {
                    relative_path: relative_path.clone(),
                    size,
                    modified_at: mtime,
                    model_signature: SEMANTIC_MODEL_SIGNATURE.into(),
                    embedding,
                });
                newly_computed += 1;
                valid_indexed += 1;
                if batch.len() >= 16 {
                    let pending = std::mem::take(&mut batch);
                    let _ = db.with_manifest(root, |connection, _| {
                        upsert_semantic_embeddings(connection, &pending)
                    });
                }
            }
        }
        if let Some(handle) = app {
            if idx + 1 == total || last_emit.elapsed().as_millis() >= 120 {
                last_emit = Instant::now();
                let _ = handle.emit(
                    "cadris://semantic-index-progress",
                    SemanticIndexProgress {
                        root: root_display.clone(),
                        processed: idx + 1,
                        total,
                        indexed: valid_indexed,
                        done: idx + 1 == total,
                    },
                );
            }
        }
    }

    if !batch.is_empty() {
        db.with_manifest(root, |connection, _| {
            upsert_semantic_embeddings(connection, &batch)
        })?;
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
    db.with_manifest(root, |connection, _| {
        rank_embeddings(connection, &query_vec, limit)
    })
}

pub(crate) fn rank_embeddings(
    connection: &rusqlite::Connection,
    query: &[f32],
    limit: usize,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let limit = limit.clamp(1, 500);
    let mut scored = Vec::with_capacity(2 * limit);
    let rank = |a: &SemanticSearchMatch, b: &SemanticSearchMatch| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    };
    visit_semantic_embeddings(
        connection,
        SEMANTIC_MODEL_SIGNATURE,
        query.len(),
        |relative_path, vector| {
            let score = dot_product(query, vector);
            if score.is_finite() && score >= 0.16 {
                scored.push(SemanticSearchMatch {
                    relative_path,
                    score,
                });
                if scored.len() == 2 * limit {
                    scored.select_nth_unstable_by(limit, rank);
                    scored.truncate(limit);
                }
            }
        },
    )?;
    scored.sort_unstable_by(rank);
    scored.truncate(limit);
    Ok(scored)
}

pub fn library_semantic_index_count(root: &Path, db: &DbState) -> Result<usize, String> {
    db.with_manifest(root, |connection, _| {
        count_semantic_embeddings(connection, SEMANTIC_MODEL_SIGNATURE)
    })
}
