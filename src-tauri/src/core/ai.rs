use crate::models::{AiDownloadProgress, AiModelInfo, AiModelStatus};
use fast_image_resize as fir;
use ort::{
    environment::Environment,
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use std::{
    cell::RefCell,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::Emitter;

thread_local! {
    static AI_RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}

#[derive(Clone, Copy)]
struct ModelSpec {
    id: &'static str,
    file_name: &'static str,
    name: &'static str,
    description: &'static str,
    url: &'static str,
    size_bytes: u64,
    blake3_hex: &'static str,
}

const NIMA_SPEC: ModelSpec = ModelSpec {
    id: "nima-aesthetic",
    file_name: "nima_mobilenet_aesthetic.onnx",
    name: "NIMA 美學品質模型",
    description: "評估畫面構圖、光影與美感（MobileNet ONNX），用於推薦最佳照片",
    url: "https://huggingface.co/cromsc/nima-mobilenet-aesthetic/resolve/9884a024f1f186109a52a111a99733f5b281e6d8/nima_mobilenet_aesthetic.onnx",
    size_bytes: 12_867_270,
    blake3_hex: "c9aaed6c0ce767aa2563a1c588654697866701209fa89725c845f21ddca7d3d3",
};

const ULTRAFACE_SPEC: ModelSpec = ModelSpec {
    id: "ultraface-320",
    file_name: "version-RFB-320.onnx",
    name: "UltraFace 人像對焦模型",
    description: "偵測人臉位置並優先評估臉部與眼部對焦清晰度，避免淺景深誤判為模糊",
    url: "https://huggingface.co/onnxmodelzoo/version-RFB-320/resolve/6fd293d22b523ec88959f104b8eef5395e3adfbc/version-RFB-320.onnx",
    size_bytes: 1_270_727,
    blake3_hex: "4c2ef850b89fa92539cf4e4dd32f5ba6dbd3fec2a26c56245c80eabfcdebc2d6",
};

const OCEC_BLINK_SPEC: ModelSpec = ModelSpec {
    id: "ocec-blink",
    file_name: "ocec_m.onnx",
    name: "OCEC 閉眼偵測模型",
    description: "評估人像雙眼開合機率，協助快速篩出閉眼或眨眼瞬間",
    url: "https://github.com/PINTO0309/OCEC/releases/download/onnx/ocec_m.onnx",
    size_bytes: 1_693_332,
    blake3_hex: "5c56c4a533b78e6639f2f36379f6aec283315fb32db52687295839d6a9a9602b",
};

const MODEL_SPECS: [ModelSpec; 3] = [NIMA_SPEC, ULTRAFACE_SPEC, OCEC_BLINK_SPEC];

pub(crate) fn build_download_agent() -> ureq::Agent {
    let tls_config = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls_config)
        .max_redirects(10)
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .new_agent()
}

pub(crate) fn file_blake3_hex(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|error| format!("無法讀取模型檔：{error}"))?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("無法驗證模型檔：{error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

static ORT_ENV: LazyLock<Result<Environment, String>> = LazyLock::new(|| {
    ort::init()
        .with_name("cadris-ai")
        .build()
        .map_err(|error| format!("無法初始化 ONNX Runtime：{error}"))
});

pub(crate) fn ensure_ort_env() -> Result<&'static Environment, String> {
    match &*ORT_ENV {
        Ok(env) => Ok(env),
        Err(error) => Err(error.clone()),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FaceBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub score: f32,
}

pub struct LoadedOnnxModels {
    pub nima: Option<Mutex<Session>>,
    pub ultraface: Option<Mutex<Session>>,
    pub eye_blink: Option<Mutex<Session>>,
    pub eye_blink_hw: (u32, u32),
    pub eye_blink_dynamic_batch: bool,
    pub engine_id: String,
    pub model_signature: String,
}

#[derive(Clone)]
pub struct AiState {
    models_dir: PathBuf,
    loaded: Arc<Mutex<Option<Arc<LoadedOnnxModels>>>>,
    download_lock: Arc<Mutex<()>>,
}

impl AiState {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            loaded: Arc::new(Mutex::new(None)),
            download_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn accelerator_label() -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "CoreML"
        }
        #[cfg(target_os = "windows")]
        {
            "DirectML"
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            "CPU"
        }
    }

    pub fn engine_id_for_accelerator(using_accelerator: bool) -> &'static str {
        if !using_accelerator {
            return "onnx-cpu";
        }
        #[cfg(target_os = "macos")]
        {
            "onnx-coreml"
        }
        #[cfg(target_os = "windows")]
        {
            "onnx-directml"
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            "onnx-cpu"
        }
    }

    fn model_path(&self, spec: ModelSpec) -> PathBuf {
        self.models_dir.join(spec.file_name)
    }

    fn is_installed(&self, spec: ModelSpec) -> bool {
        let path = self.model_path(spec);
        fs::metadata(&path)
            .map(|metadata| metadata.is_file() && metadata.len() == spec.size_bytes)
            .unwrap_or(false)
    }

    fn verify_installed(&self, spec: ModelSpec) -> bool {
        if !self.is_installed(spec) {
            return false;
        }
        let path = self.model_path(spec);
        file_blake3_hex(&path)
            .map(|digest| digest == spec.blake3_hex)
            .unwrap_or(false)
    }

    pub fn status(&self) -> AiModelStatus {
        let models = MODEL_SPECS
            .iter()
            .map(|spec| AiModelInfo {
                id: spec.id.into(),
                name: spec.name.into(),
                description: spec.description.into(),
                size_bytes: spec.size_bytes,
                installed: self.is_installed(*spec),
            })
            .collect::<Vec<_>>();
        let all_installed = models.iter().all(|model| model.installed);
        AiModelStatus {
            accelerator: Self::accelerator_label().into(),
            models_dir: self.models_dir.to_string_lossy().into_owned(),
            all_installed,
            models,
        }
    }

    pub fn model_signature(&self) -> String {
        if let Ok(guard) = self.loaded.lock() {
            if let Some(cached) = guard.as_ref() {
                return cached.model_signature.clone();
            }
        }
        format_model_signature(
            self.is_installed(NIMA_SPEC),
            self.is_installed(ULTRAFACE_SPEC),
            self.is_installed(OCEC_BLINK_SPEC),
        )
    }

    pub fn invalidate_sessions(&self) {
        if let Ok(mut guard) = self.loaded.lock() {
            *guard = None;
        }
    }

    pub fn download_models(&self, app: &tauri::AppHandle) -> Result<AiModelStatus, String> {
        let _download_guard = self
            .download_lock
            .lock()
            .map_err(|_| "AI 模型下載狀態異常，請稍後再試".to_string())?;
        fs::create_dir_all(&self.models_dir)
            .map_err(|error| format!("無法建立 AI 模型資料夾：{error}"))?;

        let agent = build_download_agent();

        for spec in MODEL_SPECS {
            if self.verify_installed(spec) {
                continue;
            }
            let target = self.model_path(spec);
            let temp = target.with_extension("onnx.tmp");
            let _ = app.emit(
                "cadris://ai-download-progress",
                AiDownloadProgress {
                    model_id: spec.id.into(),
                    model_name: spec.name.into(),
                    downloaded_bytes: 0,
                    total_bytes: spec.size_bytes,
                    done: false,
                },
            );

            let response = agent
                .get(spec.url)
                .header("User-Agent", "Cadris/0.4.0")
                .call()
                .map_err(|error| format!("無法下載 {}：{error}", spec.name))?;
            let total_bytes = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(spec.size_bytes);
            if total_bytes > spec.size_bytes.saturating_add(4096) {
                return Err(format!("{} 檔案大小異常，已中止下載", spec.name));
            }

            let mut reader = response.into_body().into_reader();
            let mut file =
                fs::File::create(&temp).map_err(|error| format!("無法建立暫存模型檔：{error}"))?;
            let mut buffer = vec![0u8; 64 * 1024];
            let mut downloaded = 0_u64;
            let mut hasher = blake3::Hasher::new();
            let mut last_emit = Instant::now();
            let max_allowed_bytes = spec.size_bytes.saturating_add(4096);

            let write_result: Result<(), String> = (|| {
                loop {
                    let read = reader
                        .read(&mut buffer)
                        .map_err(|error| format!("下載 {} 中斷：{error}", spec.name))?;
                    if read == 0 {
                        break;
                    }
                    downloaded = downloaded.saturating_add(read as u64);
                    if downloaded > max_allowed_bytes {
                        return Err(format!("下載的 {} 超出預期大小，已中止", spec.name));
                    }
                    hasher.update(&buffer[..read]);
                    file.write_all(&buffer[..read])
                        .map_err(|error| format!("寫入 {} 失敗：{error}", spec.name))?;
                    if last_emit.elapsed() >= Duration::from_millis(120) {
                        last_emit = Instant::now();
                        let _ = app.emit(
                            "cadris://ai-download-progress",
                            AiDownloadProgress {
                                model_id: spec.id.into(),
                                model_name: spec.name.into(),
                                downloaded_bytes: downloaded,
                                total_bytes,
                                done: false,
                            },
                        );
                    }
                }
                file.flush()
                    .map_err(|error| format!("完成寫入 {} 失敗：{error}", spec.name))?;
                Ok(())
            })();
            drop(file);
            if let Err(error) = write_result {
                let _ = fs::remove_file(&temp);
                return Err(error);
            }

            let digest = hasher.finalize().to_hex().to_string();
            if downloaded != spec.size_bytes || digest != spec.blake3_hex {
                let _ = fs::remove_file(&temp);
                return Err(format!("下載的 {} 完整性驗證失敗，請重試", spec.name));
            }
            fs::rename(&temp, &target).map_err(|error| {
                let _ = fs::remove_file(&temp);
                format!("無法儲存 {}：{error}", spec.name)
            })?;
        }

        let _ = app.emit(
            "cadris://ai-download-progress",
            AiDownloadProgress {
                model_id: "all".into(),
                model_name: "離線 AI 模型".into(),
                downloaded_bytes: 1,
                total_bytes: 1,
                done: true,
            },
        );
        self.invalidate_sessions();
        Ok(self.status())
    }

    pub fn delete_models(&self) -> Result<AiModelStatus, String> {
        self.invalidate_sessions();
        for spec in MODEL_SPECS {
            let path = self.model_path(spec);
            if path.exists() {
                fs::remove_file(&path)
                    .map_err(|error| format!("無法移除 {}：{error}", spec.name))?;
            }
            let temp = path.with_extension("onnx.tmp");
            if temp.exists() {
                let _ = fs::remove_file(&temp);
            }
        }
        Ok(self.status())
    }

    pub fn load_models(&self) -> Option<Arc<LoadedOnnxModels>> {
        if let Ok(guard) = self.loaded.lock() {
            if let Some(cached) = guard.as_ref() {
                return Some(cached.clone());
            }
        }

        let nima_path = self.model_path(NIMA_SPEC);
        let ultraface_path = self.model_path(ULTRAFACE_SPEC);
        let blink_path = self.model_path(OCEC_BLINK_SPEC);
        let has_nima = self.verify_installed(NIMA_SPEC);
        let has_ultraface = self.verify_installed(ULTRAFACE_SPEC);
        let has_blink = self.verify_installed(OCEC_BLINK_SPEC);
        if !has_nima && !has_ultraface && !has_blink {
            return None;
        }

        let env = ORT_ENV.as_ref().ok()?;
        let mut used_accelerator = false;

        let nima = if has_nima {
            build_session(env, &nima_path).ok().map(|(session, accel)| {
                used_accelerator |= accel;
                Mutex::new(session)
            })
        } else {
            None
        };

        let ultraface = if has_ultraface {
            build_session(env, &ultraface_path)
                .ok()
                .map(|(session, accel)| {
                    used_accelerator |= accel;
                    Mutex::new(session)
                })
        } else {
            None
        };

        let mut eye_blink_hw = (24_u32, 40_u32);
        let mut eye_blink_dynamic_batch = false;
        let eye_blink = if has_blink {
            build_session(env, &blink_path)
                .ok()
                .map(|(session, accel)| {
                    used_accelerator |= accel;
                    if let Some((h, w)) = inspect_nchw_input_hw(&session) {
                        eye_blink_hw = (h, w);
                    }
                    eye_blink_dynamic_batch = inspect_dynamic_batch(&session);
                    Mutex::new(session)
                })
        } else {
            None
        };

        if nima.is_none() && ultraface.is_none() && eye_blink.is_none() {
            return None;
        }

        let model_signature =
            format_model_signature(nima.is_some(), ultraface.is_some(), eye_blink.is_some());

        let loaded = Arc::new(LoadedOnnxModels {
            nima,
            ultraface,
            eye_blink,
            eye_blink_hw,
            eye_blink_dynamic_batch,
            engine_id: Self::engine_id_for_accelerator(used_accelerator).into(),
            model_signature,
        });
        if let Ok(mut guard) = self.loaded.lock() {
            *guard = Some(loaded.clone());
        }
        Some(loaded)
    }
}

fn build_session(env: &Environment, model_path: &Path) -> Result<(Session, bool), String> {
    #[cfg(target_os = "macos")]
    {
        let attempt: ort::Result<Session> = (|| {
            let mut builder = Session::builder(env)?
                .with_optimization_level(GraphOptimizationLevel::Level3)?
                .with_intra_threads(2)?
                .with_execution_providers([ort::ep::CoreML::default().build()])?;
            builder.commit_from_file(model_path)
        })();
        if let Ok(session) = attempt {
            return Ok((session, true));
        }
    }

    #[cfg(target_os = "windows")]
    {
        let attempt: ort::Result<Session> = (|| {
            let mut builder = Session::builder(env)?
                .with_optimization_level(GraphOptimizationLevel::Level3)?
                .with_intra_threads(2)?
                .with_execution_providers([ort::ep::DirectML::default().build()])?;
            builder.commit_from_file(model_path)
        })();
        if let Ok(session) = attempt {
            return Ok((session, true));
        }
    }

    let session = (|| -> ort::Result<Session> {
        let mut builder = Session::builder(env)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_intra_threads(2)?;
        builder.commit_from_file(model_path)
    })()
    .map_err(|error| format!("無法載入 ONNX 模型：{error}"))?;
    Ok((session, false))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct LetterboxMapping {
    pub(crate) dst_w: f32,
    pub(crate) dst_h: f32,
    pub(crate) pad_x: f32,
    pub(crate) pad_y: f32,
    pub(crate) inner_w: f32,
    pub(crate) inner_h: f32,
}

impl LetterboxMapping {
    pub(crate) fn map_box_to_source(
        self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        if ![x1, y1, x2, y2].iter().all(|v| v.is_finite())
            || self.inner_w <= 0.0
            || self.inner_h <= 0.0
        {
            return None;
        }
        let sx1 = ((x1 * self.dst_w - self.pad_x) / self.inner_w).clamp(0.0, 1.0);
        let sy1 = ((y1 * self.dst_h - self.pad_y) / self.inner_h).clamp(0.0, 1.0);
        let sx2 = ((x2 * self.dst_w - self.pad_x) / self.inner_w).clamp(0.0, 1.0);
        let sy2 = ((y2 * self.dst_h - self.pad_y) / self.inner_h).clamp(0.0, 1.0);
        Some((sx1, sy1, sx2, sy2))
    }
}

pub(crate) fn resize_rgb_letterbox(
    rgb: &image::RgbImage,
    dst_w: u32,
    dst_h: u32,
    pad_value: u8,
) -> Option<(Vec<u8>, LetterboxMapping)> {
    let (src_w, src_h) = rgb.dimensions();
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return None;
    }
    let scale = (dst_w as f64 / src_w as f64).min(dst_h as f64 / src_h as f64);
    let inner_w = ((src_w as f64 * scale).round() as u32).clamp(1, dst_w);
    let inner_h = ((src_h as f64 * scale).round() as u32).clamp(1, dst_h);
    let pad_x = (dst_w - inner_w) / 2;
    let pad_y = (dst_h - inner_h) / 2;
    let mapping = LetterboxMapping {
        dst_w: dst_w as f32,
        dst_h: dst_h as f32,
        pad_x: pad_x as f32,
        pad_y: pad_y as f32,
        inner_w: inner_w as f32,
        inner_h: inner_h as f32,
    };

    let scaled = if src_w == inner_w && src_h == inner_h {
        rgb.as_raw().clone()
    } else {
        let source =
            fir::images::ImageRef::new(src_w, src_h, rgb.as_raw(), fir::PixelType::U8x3).ok()?;
        let mut target = fir::images::Image::new(inner_w, inner_h, fir::PixelType::U8x3);
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
        AI_RESIZER
            .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
            .ok()?;
        target.into_vec()
    };

    if inner_w == dst_w && inner_h == dst_h {
        return Some((scaled, mapping));
    }

    let mut canvas = vec![pad_value; (dst_w as usize) * (dst_h as usize) * 3];
    let row_bytes = (inner_w as usize) * 3;
    let dst_stride = (dst_w as usize) * 3;
    let pad_x_bytes = (pad_x as usize) * 3;
    for row in 0..(inner_h as usize) {
        let src_start = row * row_bytes;
        let dst_start = ((pad_y as usize) + row) * dst_stride + pad_x_bytes;
        canvas[dst_start..dst_start + row_bytes]
            .copy_from_slice(&scaled[src_start..src_start + row_bytes]);
    }
    Some((canvas, mapping))
}

impl LoadedOnnxModels {
    /// Predicts an aesthetic score in `0..=100` using NIMA MobileNet ONNX (`[1, 224, 224, 3]` NHWC).
    pub fn predict_aesthetic_score(&self, rgb: &image::RgbImage) -> Option<u8> {
        let session_mutex = self.nima.as_ref()?;
        let (resized, _) = resize_rgb_letterbox(rgb, 224, 224, 128)?;
        let input_data = resized
            .into_iter()
            .map(|px| (px as f32 / 127.5) - 1.0)
            .collect::<Vec<_>>();
        let tensor = Tensor::from_array(([1_usize, 224, 224, 3], input_data)).ok()?;

        let mut session = session_mutex.lock().ok()?;
        let outputs = session.run(ort::inputs![tensor]).ok()?;
        if outputs.len() == 0 {
            return None;
        }
        let (_, probs) = outputs[0].try_extract_tensor::<f32>().ok()?;
        if probs.len() < 10 {
            return None;
        }
        let mut expected = 0.0_f32;
        let mut sum = 0.0_f32;
        for (index, &prob) in probs.iter().take(10).enumerate() {
            if !prob.is_finite() || prob < 0.0 {
                return None;
            }
            expected += (index as f32 + 1.0) * prob;
            sum += prob;
        }
        if !sum.is_finite() || sum <= 0.01 {
            return None;
        }
        let mean_1_to_10 = expected / sum;
        if !mean_1_to_10.is_finite() {
            return None;
        }
        // Map typical AVA NIMA scores (~3.2–7.4) smoothly onto 0..100 for culling comparison.
        let normalized = ((mean_1_to_10 - 3.0) / 4.2 * 100.0).clamp(0.0, 100.0);
        Some(normalized.round() as u8)
    }

    /// Detects human faces using UltraFace RFB-320 (`[1, 3, 240, 320]` NCHW).
    pub fn detect_faces(&self, rgb: &image::RgbImage) -> Vec<FaceBox> {
        let Some(session_mutex) = self.ultraface.as_ref() else {
            return Vec::new();
        };
        let Some((resized, mapping)) = resize_rgb_letterbox(rgb, 320, 240, 127) else {
            return Vec::new();
        };
        const PLANE: usize = 320 * 240;
        let mut input_data = vec![0.0_f32; 3 * PLANE];
        for (pixel_index, chunk) in resized.as_chunks::<3>().0.iter().enumerate() {
            input_data[pixel_index] = (chunk[0] as f32 - 127.0) / 128.0;
            input_data[PLANE + pixel_index] = (chunk[1] as f32 - 127.0) / 128.0;
            input_data[2 * PLANE + pixel_index] = (chunk[2] as f32 - 127.0) / 128.0;
        }
        let Ok(tensor) = Tensor::from_array(([1_usize, 3, 240, 320], input_data)) else {
            return Vec::new();
        };
        let Ok(mut session) = session_mutex.lock() else {
            return Vec::new();
        };
        let Ok(outputs) = session.run(ort::inputs![tensor]) else {
            return Vec::new();
        };
        if outputs.len() < 2 {
            return Vec::new();
        }
        let Ok((_, scores)) = outputs[0].try_extract_tensor::<f32>() else {
            return Vec::new();
        };
        let Ok((_, boxes)) = outputs[1].try_extract_tensor::<f32>() else {
            return Vec::new();
        };

        let mut candidates = Vec::new();
        let count = (scores.len() / 2).min(boxes.len() / 4);
        for index in 0..count {
            let face_score = scores[index * 2 + 1];
            if !face_score.is_finite() || face_score < 0.70 {
                continue;
            }
            let Some((x1, y1, x2, y2)) = mapping.map_box_to_source(
                boxes[index * 4],
                boxes[index * 4 + 1],
                boxes[index * 4 + 2],
                boxes[index * 4 + 3],
            ) else {
                continue;
            };
            if x2 - x1 < 0.03 || y2 - y1 < 0.03 {
                continue;
            }
            candidates.push(FaceBox {
                x1,
                y1,
                x2,
                y2,
                score: face_score,
            });
        }
        nms_faces(candidates, 0.35, 8)
    }

    fn prepare_eye_patch_nchw(&self, eye_rgb: &image::RgbImage) -> Option<Vec<f32>> {
        let (dst_h, dst_w) = self.eye_blink_hw;
        let (src_w, src_h) = eye_rgb.dimensions();
        if src_w < 4 || src_h < 4 || dst_w == 0 || dst_h == 0 {
            return None;
        }
        let source =
            fir::images::ImageRef::new(src_w, src_h, eye_rgb.as_raw(), fir::PixelType::U8x3)
                .ok()?;
        let mut target = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x3);
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
        AI_RESIZER
            .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
            .ok()?;
        let resized = target.into_vec();
        let plane = (dst_w as usize) * (dst_h as usize);
        let mut input_data = vec![0.0_f32; 3 * plane];
        for (pixel_index, chunk) in resized.as_chunks::<3>().0.iter().enumerate() {
            input_data[pixel_index] = chunk[0] as f32 / 255.0;
            input_data[plane + pixel_index] = chunk[1] as f32 / 255.0;
            input_data[2 * plane + pixel_index] = chunk[2] as f32 / 255.0;
        }
        Some(input_data)
    }

    /// Runs OCEC (`[1, 3, H, W]` RGB `[0..1]`) on a cropped eye patch and returns `prob_open` in `0.0..=1.0`.
    pub fn predict_eye_patch_open_prob(&self, eye_rgb: &image::RgbImage) -> Option<f32> {
        let session_mutex = self.eye_blink.as_ref()?;
        let (dst_h, dst_w) = self.eye_blink_hw;
        let input_data = self.prepare_eye_patch_nchw(eye_rgb)?;
        let tensor =
            Tensor::from_array(([1_usize, 3, dst_h as usize, dst_w as usize], input_data)).ok()?;
        let mut session = session_mutex.lock().ok()?;
        let outputs = session.run(ort::inputs![tensor]).ok()?;
        if outputs.len() == 0 {
            return None;
        }
        let (_, values) = outputs[0].try_extract_tensor::<f32>().ok()?;
        let raw = *values.first()?;
        if !raw.is_finite() {
            return None;
        }
        Some(raw.clamp(0.0, 1.0))
    }

    /// Runs a single batched OCEC forward pass (`[N, 3, H, W]`) when dynamic batch is supported.
    fn predict_eye_patches_batch(&self, crops: &[image::RgbImage]) -> Option<Vec<f32>> {
        if crops.is_empty() || !self.eye_blink_dynamic_batch {
            return None;
        }
        let session_mutex = self.eye_blink.as_ref()?;
        let (dst_h, dst_w) = self.eye_blink_hw;
        let per_crop_len = 3 * (dst_w as usize) * (dst_h as usize);
        let mut batch_data = Vec::with_capacity(crops.len() * per_crop_len);
        for crop in crops {
            batch_data.extend_from_slice(&self.prepare_eye_patch_nchw(crop)?);
        }
        let batch = crops.len();
        let tensor =
            Tensor::from_array(([batch, 3, dst_h as usize, dst_w as usize], batch_data)).ok()?;
        let mut session = session_mutex.lock().ok()?;
        let outputs = session.run(ort::inputs![tensor]).ok()?;
        if outputs.len() == 0 {
            return None;
        }
        let (_, values) = outputs[0].try_extract_tensor::<f32>().ok()?;
        if values.len() < batch {
            return None;
        }
        let stride = values.len() / batch;
        let mut probs = Vec::with_capacity(batch);
        for index in 0..batch {
            let raw = values[index * stride];
            if !raw.is_finite() {
                return None;
            }
            probs.push(raw.clamp(0.0, 1.0));
        }
        Some(probs)
    }

    /// Estimates eye-open probability for a detected face by scoring left & right anatomical eye bands.
    pub fn predict_face_eye_open_prob(&self, rgb: &image::RgbImage, face: FaceBox) -> Option<f32> {
        self.eye_blink.as_ref()?;
        let (img_w, img_h) = rgb.dimensions();
        let fx0 = face.x1 * img_w as f32;
        let fy0 = face.y1 * img_h as f32;
        let fw = (face.x2 - face.x1) * img_w as f32;
        let fh = (face.y2 - face.y1) * img_h as f32;
        if fw < 24.0 || fh < 24.0 {
            return None;
        }
        let regions = [
            (fx0 + fw * 0.12, fy0 + fh * 0.22, fw * 0.36, fh * 0.26),
            (fx0 + fw * 0.52, fy0 + fh * 0.22, fw * 0.36, fh * 0.26),
        ];
        let mut crops = Vec::with_capacity(2);
        for (rx, ry, rw, rh) in regions {
            let x0 = (rx.floor() as i64).clamp(0, img_w.saturating_sub(1) as i64) as u32;
            let y0 = (ry.floor() as i64).clamp(0, img_h.saturating_sub(1) as i64) as u32;
            let w = (rw.ceil() as u32).min(img_w.saturating_sub(x0));
            let h = (rh.ceil() as u32).min(img_h.saturating_sub(y0));
            if w < 6 || h < 4 {
                continue;
            }
            crops.push(image::imageops::crop_imm(rgb, x0, y0, w, h).to_image());
        }
        if crops.is_empty() {
            return None;
        }
        let probs = if crops.len() > 1 {
            self.predict_eye_patches_batch(&crops).unwrap_or_else(|| {
                crops
                    .iter()
                    .filter_map(|crop| self.predict_eye_patch_open_prob(crop))
                    .collect()
            })
        } else {
            crops
                .iter()
                .filter_map(|crop| self.predict_eye_patch_open_prob(crop))
                .collect()
        };
        if probs.is_empty() {
            return None;
        }
        // Use max(left, right) blended with mean so a slight side profile doesn't false-positive as blink,
        // while both eyes closed stays clearly low.
        let mean = probs.iter().sum::<f32>() / probs.len() as f32;
        let max_p = probs.iter().copied().fold(0.0_f32, f32::max);
        Some((0.55 * mean + 0.45 * max_p).clamp(0.0, 1.0))
    }
}

fn format_model_signature(has_nima: bool, has_ultraface: bool, has_blink: bool) -> String {
    let mut parts = Vec::new();
    if has_nima {
        parts.push(NIMA_SPEC.id);
    }
    if has_ultraface {
        parts.push(ULTRAFACE_SPEC.id);
    }
    if has_blink {
        parts.push(OCEC_BLINK_SPEC.id);
    }
    if parts.is_empty() {
        "v1:local-vision".into()
    } else {
        format!("v1:{}", parts.join("+"))
    }
}

fn inspect_nchw_input_hw(session: &Session) -> Option<(u32, u32)> {
    let input = session.inputs().first()?;
    let shape = input.dtype().tensor_shape()?;
    if shape.len() >= 4 && shape[2] > 0 && shape[3] > 0 {
        Some((shape[2] as u32, shape[3] as u32))
    } else {
        None
    }
}

fn inspect_dynamic_batch(session: &Session) -> bool {
    session
        .inputs()
        .first()
        .and_then(|input| input.dtype().tensor_shape())
        .is_some_and(|shape| !shape.is_empty() && shape[0] < 0)
}

fn iou(a: FaceBox, b: FaceBox) -> f32 {
    let inter_x1 = a.x1.max(b.x1);
    let inter_y1 = a.y1.max(b.y1);
    let inter_x2 = a.x2.min(b.x2);
    let inter_y2 = a.y2.min(b.y2);
    let inter_w = (inter_x2 - inter_x1).max(0.0);
    let inter_h = (inter_y2 - inter_y1).max(0.0);
    let inter = inter_w * inter_h;
    let area_a = (a.x2 - a.x1).max(0.0) * (a.y2 - a.y1).max(0.0);
    let area_b = (b.x2 - b.x1).max(0.0) * (b.y2 - b.y1).max(0.0);
    let union = area_a + area_b - inter;
    if union <= 1e-6 {
        0.0
    } else {
        inter / union
    }
}

fn nms_faces(mut candidates: Vec<FaceBox>, iou_threshold: f32, max_faces: usize) -> Vec<FaceBox> {
    candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    let mut selected = Vec::new();
    for candidate in candidates {
        if selected
            .iter()
            .any(|kept: &FaceBox| iou(*kept, candidate) > iou_threshold)
        {
            continue;
        }
        selected.push(candidate);
        if selected.len() >= max_faces {
            break;
        }
    }
    selected
}
