use crate::models::{AiDownloadProgress, AiModelInfo, AiModelStatus};
use fast_image_resize as fir;
use ort::{
    environment::Environment,
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::Emitter;

#[derive(Clone, Copy)]
struct ModelSpec {
    id: &'static str,
    file_name: &'static str,
    name: &'static str,
    description: &'static str,
    url: &'static str,
    size_bytes: u64,
}

const NIMA_SPEC: ModelSpec = ModelSpec {
    id: "nima-aesthetic",
    file_name: "nima_mobilenet_aesthetic.onnx",
    name: "NIMA 美學品質模型",
    description: "評估畫面構圖、光影與美感（MobileNet ONNX），用於推薦最佳照片",
    url: "https://huggingface.co/cromsc/nima-mobilenet-aesthetic/resolve/main/nima_mobilenet_aesthetic.onnx",
    size_bytes: 12_867_270,
};

const ULTRAFACE_SPEC: ModelSpec = ModelSpec {
    id: "ultraface-320",
    file_name: "version-RFB-320.onnx",
    name: "UltraFace 人像對焦模型",
    description: "偵測人臉位置並優先評估臉部與眼部對焦清晰度，避免淺景深誤判為模糊",
    url: "https://huggingface.co/onnxmodelzoo/version-RFB-320/resolve/6fd293d22b523ec88959f104b8eef5395e3adfbc/version-RFB-320.onnx",
    size_bytes: 1_270_727,
};

const MODEL_SPECS: [ModelSpec; 2] = [NIMA_SPEC, ULTRAFACE_SPEC];

static ORT_ENV: LazyLock<Result<Environment, String>> = LazyLock::new(|| {
    ort::init()
        .with_name("cadris-ai")
        .build()
        .map_err(|error| format!("無法初始化 ONNX Runtime：{error}"))
});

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
    pub engine_id: String,
}

#[derive(Clone)]
pub struct AiState {
    models_dir: PathBuf,
    loaded: Arc<Mutex<Option<Arc<LoadedOnnxModels>>>>,
}

impl AiState {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            loaded: Arc::new(Mutex::new(None)),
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
            .map(|metadata| metadata.is_file() && metadata.len() > 100_000)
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

    pub fn invalidate_sessions(&self) {
        if let Ok(mut guard) = self.loaded.lock() {
            *guard = None;
        }
    }

    pub fn download_models(&self, app: &tauri::AppHandle) -> Result<AiModelStatus, String> {
        fs::create_dir_all(&self.models_dir)
            .map_err(|error| format!("無法建立 AI 模型資料夾：{error}"))?;

        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(300)))
            .build()
            .new_agent();

        for spec in MODEL_SPECS {
            if self.is_installed(spec) {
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
                .call()
                .map_err(|error| format!("無法下載 {}：{error}", spec.name))?;
            let total_bytes = response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(spec.size_bytes);

            let mut reader = response.into_body().into_reader();
            let mut file =
                fs::File::create(&temp).map_err(|error| format!("無法建立暫存模型檔：{error}"))?;
            let mut buffer = vec![0u8; 64 * 1024];
            let mut downloaded = 0_u64;
            let mut last_emit = Instant::now();

            loop {
                let read = reader
                    .read(&mut buffer)
                    .map_err(|error| format!("下載 {} 中斷：{error}", spec.name))?;
                if read == 0 {
                    break;
                }
                file.write_all(&buffer[..read])
                    .map_err(|error| format!("寫入 {} 失敗：{error}", spec.name))?;
                downloaded += read as u64;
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
            drop(file);

            if downloaded < 100_000 {
                let _ = fs::remove_file(&temp);
                return Err(format!("下載的 {} 檔案不完整", spec.name));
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
        let has_nima = self.is_installed(NIMA_SPEC);
        let has_ultraface = self.is_installed(ULTRAFACE_SPEC);
        if !has_nima && !has_ultraface {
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

        if nima.is_none() && ultraface.is_none() {
            return None;
        }

        let loaded = Arc::new(LoadedOnnxModels {
            nima,
            ultraface,
            engine_id: Self::engine_id_for_accelerator(used_accelerator).into(),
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

fn resize_rgb_exact(rgb: &image::RgbImage, dst_w: u32, dst_h: u32) -> Option<Vec<u8>> {
    let (src_w, src_h) = rgb.dimensions();
    if src_w == 0 || src_h == 0 {
        return None;
    }
    if src_w == dst_w && src_h == dst_h {
        return Some(rgb.as_raw().clone());
    }
    let source =
        fir::images::ImageRef::new(src_w, src_h, rgb.as_raw(), fir::PixelType::U8x3).ok()?;
    let mut target = fir::images::Image::new(dst_w, dst_h, fir::PixelType::U8x3);
    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
    fir::Resizer::new()
        .resize(&source, &mut target, &options)
        .ok()?;
    Some(target.into_vec())
}

impl LoadedOnnxModels {
    /// Predicts an aesthetic score in `0..=100` using NIMA MobileNet ONNX (`[1, 224, 224, 3]` NHWC).
    pub fn predict_aesthetic_score(&self, rgb: &image::RgbImage) -> Option<u8> {
        let session_mutex = self.nima.as_ref()?;
        let resized = resize_rgb_exact(rgb, 224, 224)?;
        let input_data = resized
            .into_iter()
            .map(|px| (px as f32 / 127.5) - 1.0)
            .collect::<Vec<_>>();
        let tensor = Tensor::from_array(([1_usize, 224, 224, 3], input_data)).ok()?;

        let mut session = session_mutex.lock().ok()?;
        let outputs = session.run(ort::inputs![tensor]).ok()?;
        let (_, probs) = outputs[0].try_extract_tensor::<f32>().ok()?;
        if probs.len() < 10 {
            return None;
        }
        let mut expected = 0.0_f32;
        let mut sum = 0.0_f32;
        for (index, &prob) in probs.iter().take(10).enumerate() {
            expected += (index as f32 + 1.0) * prob;
            sum += prob;
        }
        if sum <= 0.01 {
            return None;
        }
        let mean_1_to_10 = expected / sum;
        // Map typical AVA NIMA scores (~3.2–7.4) smoothly onto 0..100 for culling comparison.
        let normalized = ((mean_1_to_10 - 3.0) / 4.2 * 100.0).clamp(0.0, 100.0);
        Some(normalized.round() as u8)
    }

    /// Detects human faces using UltraFace RFB-320 (`[1, 3, 240, 320]` NCHW).
    pub fn detect_faces(&self, rgb: &image::RgbImage) -> Vec<FaceBox> {
        let Some(session_mutex) = self.ultraface.as_ref() else {
            return Vec::new();
        };
        let Some(resized) = resize_rgb_exact(rgb, 320, 240) else {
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
            if face_score < 0.70 {
                continue;
            }
            let x1 = boxes[index * 4].clamp(0.0, 1.0);
            let y1 = boxes[index * 4 + 1].clamp(0.0, 1.0);
            let x2 = boxes[index * 4 + 2].clamp(0.0, 1.0);
            let y2 = boxes[index * 4 + 3].clamp(0.0, 1.0);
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
