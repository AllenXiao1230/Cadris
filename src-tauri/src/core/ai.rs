use crate::models::{AiDownloadProgress, AiModelInfo, AiModelStatus};
use fast_image_resize as fir;
use ort::{
    environment::Environment,
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use std::{
    cell::RefCell,
    collections::HashMap,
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

/// Selectable offline AI model pack: lightweight Standard (~15.8 MB) or high-accuracy Pro (~176 MB).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AiTier {
    #[default]
    Standard,
    Pro,
}

impl AiTier {
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some(value) if value.eq_ignore_ascii_case("pro") => Self::Pro,
            _ => Self::Standard,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Pro => "pro",
        }
    }

    fn specs(self) -> &'static [ModelSpec] {
        match self {
            Self::Standard => &STANDARD_MODEL_SPECS,
            Self::Pro => &PRO_MODEL_SPECS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelRole {
    Aesthetic,
    Face,
    Blink,
}

#[derive(Clone, Copy)]
struct ModelFileSpec {
    file_name: &'static str,
    url: &'static str,
    size_bytes: u64,
    blake3_hex: &'static str,
}

#[derive(Clone, Copy)]
struct ModelSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    tier: AiTier,
    role: ModelRole,
    /// All files must live in the same tier directory (e.g. `.onnx` + external `.onnx.data`).
    files: &'static [ModelFileSpec],
}

impl ModelSpec {
    fn total_size_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size_bytes).sum()
    }
}

const NIMA_SPEC: ModelSpec = ModelSpec {
    id: "nima-aesthetic",
    name: "NIMA 美學品質模型",
    description: "評估畫面構圖、光影與美感（MobileNet ONNX），用於推薦最佳照片",
    tier: AiTier::Standard,
    role: ModelRole::Aesthetic,
    files: &[ModelFileSpec {
        file_name: "nima_mobilenet_aesthetic.onnx",
        url: "https://huggingface.co/cromsc/nima-mobilenet-aesthetic/resolve/9884a024f1f186109a52a111a99733f5b281e6d8/nima_mobilenet_aesthetic.onnx",
        size_bytes: 12_867_270,
        blake3_hex: "c9aaed6c0ce767aa2563a1c588654697866701209fa89725c845f21ddca7d3d3",
    }],
};

const ULTRAFACE_SPEC: ModelSpec = ModelSpec {
    id: "ultraface-320",
    name: "UltraFace 人像對焦模型",
    description: "偵測人臉位置並優先評估臉部與眼部對焦清晰度，避免淺景深誤判為模糊",
    tier: AiTier::Standard,
    role: ModelRole::Face,
    files: &[ModelFileSpec {
        file_name: "version-RFB-320.onnx",
        url: "https://huggingface.co/onnxmodelzoo/version-RFB-320/resolve/6fd293d22b523ec88959f104b8eef5395e3adfbc/version-RFB-320.onnx",
        size_bytes: 1_270_727,
        blake3_hex: "4c2ef850b89fa92539cf4e4dd32f5ba6dbd3fec2a26c56245c80eabfcdebc2d6",
    }],
};

const OCEC_BLINK_SPEC: ModelSpec = ModelSpec {
    id: "ocec-blink",
    name: "OCEC 閉眼偵測模型",
    description: "評估人像雙眼開合機率，協助快速篩出閉眼或眨眼瞬間",
    tier: AiTier::Standard,
    role: ModelRole::Blink,
    files: &[ModelFileSpec {
        file_name: "ocec_m.onnx",
        url: "https://github.com/PINTO0309/OCEC/releases/download/onnx/ocec_m.onnx",
        size_bytes: 1_693_332,
        blake3_hex: "5c56c4a533b78e6639f2f36379f6aec283315fb32db52687295839d6a9a9602b",
    }],
};

const CLIPIQA_SPEC: ModelSpec = ModelSpec {
    id: "clipiqa-plus",
    name: "CLIP-IQA+ 專業畫質模型",
    description: "以 CLIP ResNet-50 與學習式提示詞評估清晰度、雜訊與整體畫質（KonIQ-10k 訓練），推薦更貼近人眼判斷",
    tier: AiTier::Pro,
    role: ModelRole::Aesthetic,
    files: &[
        ModelFileSpec {
            file_name: "clipiqa_model.onnx",
            url: "https://huggingface.co/86Cao/IQA-ONNX-Models/resolve/2e32ab1ad40c592da9d199f4c7fb8a2383bbae94/clipiqa_model.onnx",
            size_bytes: 409_923,
            blake3_hex: "e25f6f1fbbdfe8668cde1cf731d9caf8cdd04b2b20abd19f39924d106c94efaf",
        },
        ModelFileSpec {
            file_name: "clipiqa_model.onnx.data",
            url: "https://huggingface.co/86Cao/IQA-ONNX-Models/resolve/2e32ab1ad40c592da9d199f4c7fb8a2383bbae94/clipiqa_model.onnx.data",
            size_bytes: 152_764_416,
            blake3_hex: "49462ccb27d7ee5df2e151dd50ddc97a3cac998497d5aa5644468b91eb357753",
        },
    ],
};

const SCRFD_10G_SPEC: ModelSpec = ModelSpec {
    id: "scrfd-10g",
    name: "SCRFD-10G 人臉與眼部定位模型",
    description: "高精度偵測人臉與五點特徵（雙眼、鼻尖、嘴角），直接量測眼部對焦並支援 E 鍵眼睛定位",
    tier: AiTier::Pro,
    role: ModelRole::Face,
    files: &[ModelFileSpec {
        file_name: "scrfd_10g.onnx",
        url: "https://huggingface.co/globalnebula/insightface-buffalo-l-onnx/resolve/3f65a8f3a4b68c6b13bff9103f299aba5be18cdf/scrfd_10g.onnx",
        size_bytes: 16_923_827,
        blake3_hex: "fa3e5d8c62722a7b7122dc185245236589dcf0b3b5c9c5561cc742ce356fba56",
    }],
};

const OCEC_L_SPEC: ModelSpec = ModelSpec {
    id: "ocec-l-blink",
    name: "OCEC-L 高精度閉眼偵測模型",
    description: "以五點特徵精準裁切雙眼後評估開合機率，降低側臉、小臉與瀏海造成的誤判",
    tier: AiTier::Pro,
    role: ModelRole::Blink,
    files: &[ModelFileSpec {
        file_name: "ocec_l.onnx",
        url: "https://github.com/PINTO0309/OCEC/releases/download/onnx/ocec_l.onnx",
        size_bytes: 6_372_200,
        blake3_hex: "219c1ac0bf7a7476bad286d9add316f31d45b706a410161a4e6c3d1a2db727c0",
    }],
};

const STANDARD_MODEL_SPECS: [ModelSpec; 3] = [NIMA_SPEC, ULTRAFACE_SPEC, OCEC_BLINK_SPEC];
const PRO_MODEL_SPECS: [ModelSpec; 3] = [CLIPIQA_SPEC, SCRFD_10G_SPEC, OCEC_L_SPEC];
const MODEL_ROLES: [ModelRole; 3] = [ModelRole::Aesthetic, ModelRole::Face, ModelRole::Blink];

fn spec_for_role(tier: AiTier, role: ModelRole) -> ModelSpec {
    *tier
        .specs()
        .iter()
        .find(|spec| spec.role == role)
        .expect("every tier defines all model roles")
}

pub(crate) fn build_download_agent() -> ureq::Agent {
    let tls_config = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls_config)
        .max_redirects(10)
        .timeout_global(Some(Duration::from_secs(900)))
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

/// Normalized (`0..=1`) face box, optionally with SCRFD eye & 5-point landmarks in source-image coordinates.
#[derive(Clone, Copy, Debug)]
pub struct FaceBox {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub score: f32,
    pub left_eye: Option<(f32, f32)>,
    pub right_eye: Option<(f32, f32)>,
    pub landmarks: Option<[(f32, f32); 5]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AestheticKind {
    Nima,
    ClipIqa,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceDetectorKind {
    UltraFace,
    Scrfd,
}

pub struct LoadedOnnxModels {
    pub aesthetic: Option<(AestheticKind, Mutex<Session>)>,
    pub aesthetic_dynamic_batch: bool,
    pub face_detector: Option<(FaceDetectorKind, Mutex<Session>)>,
    pub eye_blink: Option<Mutex<Session>>,
    pub eye_blink_hw: (u32, u32),
    pub eye_blink_dynamic_batch: bool,
    pub engine_id: String,
    pub model_signature: String,
}

#[derive(Clone)]
pub struct AiState {
    models_dir: PathBuf,
    loaded: Arc<Mutex<HashMap<AiTier, Arc<LoadedOnnxModels>>>>,
    download_lock: Arc<Mutex<()>>,
}

impl AiState {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            loaded: Arc::new(Mutex::new(HashMap::new())),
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

    fn tier_dir(&self, tier: AiTier) -> PathBuf {
        match tier {
            AiTier::Standard => self.models_dir.clone(),
            AiTier::Pro => self.models_dir.join("pro"),
        }
    }

    fn file_path(&self, spec: ModelSpec, file: &ModelFileSpec) -> PathBuf {
        self.tier_dir(spec.tier).join(file.file_name)
    }

    fn primary_path(&self, spec: ModelSpec) -> PathBuf {
        self.file_path(spec, &spec.files[0])
    }

    fn is_installed(&self, spec: ModelSpec) -> bool {
        spec.files.iter().all(|file| {
            fs::symlink_metadata(self.file_path(spec, file))
                .map(|metadata| metadata.file_type().is_file() && metadata.len() == file.size_bytes)
                .unwrap_or(false)
        })
    }

    fn verify_installed(&self, spec: ModelSpec) -> bool {
        self.is_installed(spec)
            && spec.files.iter().all(|file| {
                file_blake3_hex(&self.file_path(spec, file))
                    .map(|digest| digest == file.blake3_hex)
                    .unwrap_or(false)
            })
    }

    fn tier_installed(&self, tier: AiTier) -> bool {
        tier.specs().iter().all(|spec| self.is_installed(*spec))
    }

    pub fn status(&self, tier: AiTier) -> AiModelStatus {
        let specs = tier.specs();
        let models = specs
            .iter()
            .map(|spec| AiModelInfo {
                id: spec.id.into(),
                name: spec.name.into(),
                description: spec.description.into(),
                size_bytes: spec.total_size_bytes(),
                installed: self.is_installed(*spec),
            })
            .collect::<Vec<_>>();
        let all_installed = models.iter().all(|model| model.installed);
        AiModelStatus {
            tier: tier.as_str().into(),
            accelerator: Self::accelerator_label().into(),
            models_dir: self.tier_dir(tier).to_string_lossy().into_owned(),
            all_installed,
            total_size_bytes: specs.iter().map(ModelSpec::total_size_bytes).sum(),
            standard_installed: self.tier_installed(AiTier::Standard),
            pro_installed: self.tier_installed(AiTier::Pro),
            models,
        }
    }

    /// Picks one model per role. Pro prefers Pro models and falls back per-role to installed
    /// Standard models, so a partially downloaded Pro pack never makes analysis worse.
    fn resolve_role_specs(
        &self,
        tier: AiTier,
        available: impl Fn(ModelSpec) -> bool,
    ) -> Vec<ModelSpec> {
        MODEL_ROLES
            .iter()
            .filter_map(|role| {
                let mut candidates = Vec::with_capacity(2);
                if tier == AiTier::Pro {
                    candidates.push(spec_for_role(AiTier::Pro, *role));
                }
                candidates.push(spec_for_role(AiTier::Standard, *role));
                candidates.into_iter().find(|spec| available(*spec))
            })
            .collect()
    }

    pub fn model_signature(&self, tier: AiTier) -> String {
        if let Ok(guard) = self.loaded.lock() {
            if let Some(cached) = guard.get(&tier) {
                return cached.model_signature.clone();
            }
        }
        format_model_signature(&self.resolve_role_specs(tier, |spec| self.is_installed(spec)))
    }

    pub fn invalidate_sessions(&self) {
        if let Ok(mut guard) = self.loaded.lock() {
            guard.clear();
        }
    }

    pub fn download_models(
        &self,
        app: &tauri::AppHandle,
        tier: AiTier,
    ) -> Result<AiModelStatus, String> {
        let _download_guard = self
            .download_lock
            .lock()
            .map_err(|_| "AI 模型下載狀態異常，請稍後再試".to_string())?;
        fs::create_dir_all(self.tier_dir(tier))
            .map_err(|error| format!("無法建立 AI 模型資料夾：{error}"))?;

        let agent = build_download_agent();
        for spec in tier.specs() {
            if self.verify_installed(*spec) {
                continue;
            }
            self.download_spec(&agent, app, *spec)?;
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
        Ok(self.status(tier))
    }

    /// Downloads every file of a model into `.tmp` siblings, verifies exact size + BLAKE3,
    /// then renames them into place together so external-data models are never half-installed.
    fn download_spec(
        &self,
        agent: &ureq::Agent,
        app: &tauri::AppHandle,
        spec: ModelSpec,
    ) -> Result<(), String> {
        let spec_total = spec.total_size_bytes();
        let mut spec_downloaded = 0_u64;
        let mut staged: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(spec.files.len());
        let emit = |downloaded: u64| {
            let _ = app.emit(
                "cadris://ai-download-progress",
                AiDownloadProgress {
                    model_id: spec.id.into(),
                    model_name: spec.name.into(),
                    downloaded_bytes: downloaded,
                    total_bytes: spec_total,
                    done: false,
                },
            );
        };
        let cleanup = |staged: &[(PathBuf, PathBuf)]| {
            for (temp, _) in staged {
                let _ = fs::remove_file(temp);
            }
        };
        emit(0);

        for file in spec.files {
            let target = self.file_path(spec, file);
            let temp = target.with_file_name(format!("{}.tmp", file.file_name));
            let result = download_file_verified(agent, spec.name, file, &temp, |file_bytes| {
                emit(spec_downloaded + file_bytes);
            });
            if let Err(error) = result {
                let _ = fs::remove_file(&temp);
                cleanup(&staged);
                return Err(error);
            }
            spec_downloaded += file.size_bytes;
            staged.push((temp, target));
        }

        for (temp, target) in &staged {
            if let Err(error) = fs::rename(temp, target) {
                cleanup(&staged);
                return Err(format!("無法儲存 {}：{error}", spec.name));
            }
        }
        emit(spec_total);
        Ok(())
    }

    pub fn delete_models(&self, tier: AiTier) -> Result<AiModelStatus, String> {
        self.invalidate_sessions();
        for spec in tier.specs() {
            for file in spec.files {
                let path = self.file_path(*spec, file);
                if path.exists() {
                    fs::remove_file(&path)
                        .map_err(|error| format!("無法移除 {}：{error}", spec.name))?;
                }
                let temp = path.with_file_name(format!("{}.tmp", file.file_name));
                if temp.exists() {
                    let _ = fs::remove_file(&temp);
                }
            }
        }
        if tier == AiTier::Pro {
            // Only removes the directory when it is empty; never touches unrelated files.
            let _ = fs::remove_dir(self.tier_dir(AiTier::Pro));
        }
        Ok(self.status(tier))
    }

    pub fn load_models(&self, tier: AiTier) -> Option<Arc<LoadedOnnxModels>> {
        // Concurrent analysis requests must share the same model initialization.
        let mut guard = self.loaded.lock().ok()?;
        if let Some(cached) = guard.get(&tier) {
            return Some(cached.clone());
        }

        let specs = self.resolve_role_specs(tier, |spec| self.verify_installed(spec));
        if specs.is_empty() {
            return None;
        }
        let env = ORT_ENV.as_ref().ok()?;
        let mut used_accelerator = false;
        let mut loaded_specs = Vec::with_capacity(specs.len());
        let mut aesthetic = None;
        let mut aesthetic_dynamic_batch = false;
        let mut face_detector = None;
        let mut eye_blink = None;
        let mut eye_blink_hw = (24_u32, 40_u32);
        let mut eye_blink_dynamic_batch = false;

        for spec in specs {
            let Ok((session, accel)) = build_session(env, &self.primary_path(spec)) else {
                continue;
            };
            used_accelerator |= accel;
            loaded_specs.push(spec);
            match spec.role {
                ModelRole::Aesthetic => {
                    let kind = if spec.id == CLIPIQA_SPEC.id {
                        AestheticKind::ClipIqa
                    } else {
                        AestheticKind::Nima
                    };
                    aesthetic_dynamic_batch = inspect_dynamic_batch(&session);
                    aesthetic = Some((kind, Mutex::new(session)));
                }
                ModelRole::Face => {
                    let kind = if spec.id == SCRFD_10G_SPEC.id {
                        FaceDetectorKind::Scrfd
                    } else {
                        FaceDetectorKind::UltraFace
                    };
                    face_detector = Some((kind, Mutex::new(session)));
                }
                ModelRole::Blink => {
                    if let Some((h, w)) = inspect_nchw_input_hw(&session) {
                        eye_blink_hw = (h, w);
                    }
                    eye_blink_dynamic_batch = inspect_dynamic_batch(&session);
                    eye_blink = Some(Mutex::new(session));
                }
            }
        }

        if loaded_specs.is_empty() {
            return None;
        }

        let loaded = Arc::new(LoadedOnnxModels {
            aesthetic,
            aesthetic_dynamic_batch,
            face_detector,
            eye_blink,
            eye_blink_hw,
            eye_blink_dynamic_batch,
            engine_id: Self::engine_id_for_accelerator(used_accelerator).into(),
            model_signature: format_model_signature(&loaded_specs),
        });
        guard.insert(tier, loaded.clone());
        Some(loaded)
    }
}

fn download_file_verified(
    agent: &ureq::Agent,
    model_name: &str,
    file: &ModelFileSpec,
    temp: &Path,
    mut on_progress: impl FnMut(u64),
) -> Result<(), String> {
    let response = agent
        .get(file.url)
        .header("User-Agent", concat!("Cadris/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|error| format!("無法下載 {model_name}：{error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "無法下載 {model_name}：伺服器回應狀態碼 {}",
            response.status().as_u16()
        ));
    }
    let max_allowed_bytes = file.size_bytes.saturating_add(4096);
    let total_bytes = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(file.size_bytes);
    if total_bytes > max_allowed_bytes {
        return Err(format!("{model_name} 檔案大小異常，已中止下載"));
    }

    let mut reader = response.into_body().into_reader();
    let _ = fs::remove_file(temp);
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|error| format!("無法建立暫存模型檔：{error}"))?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut downloaded = 0_u64;
    let mut hasher = blake3::Hasher::new();
    let mut last_emit = Instant::now();
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("下載 {model_name} 中斷：{error}"))?;
        if read == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(read as u64);
        if downloaded > max_allowed_bytes {
            return Err(format!("下載的 {model_name} 超出預期大小，已中止"));
        }
        hasher.update(&buffer[..read]);
        output
            .write_all(&buffer[..read])
            .map_err(|error| format!("寫入 {model_name} 失敗：{error}"))?;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            last_emit = Instant::now();
            on_progress(downloaded);
        }
    }
    output
        .flush()
        .map_err(|error| format!("完成寫入 {model_name} 失敗：{error}"))?;
    drop(output);

    let digest = hasher.finalize().to_hex().to_string();
    if downloaded != file.size_bytes || digest != file.blake3_hex {
        return Err(format!("下載的 {model_name} 完整性驗證失敗，請重試"));
    }
    Ok(())
}

pub(crate) fn build_session(
    env: &Environment,
    model_path: &Path,
) -> Result<(Session, bool), String> {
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
                .with_memory_pattern(false)?
                .with_parallel_execution(false)?
                .with_execution_providers([ort::ep::DirectML::default()
                    .build()
                    .error_on_failure()])?;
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

    pub(crate) fn map_point_to_source(self, x: f32, y: f32) -> Option<(f32, f32)> {
        if !x.is_finite() || !y.is_finite() || self.inner_w <= 0.0 || self.inner_h <= 0.0 {
            return None;
        }
        let sx = ((x * self.dst_w - self.pad_x) / self.inner_w).clamp(0.0, 1.0);
        let sy = ((y * self.dst_h - self.pad_y) / self.inner_h).clamp(0.0, 1.0);
        Some((sx, sy))
    }
}

/// Resizes to exactly `dst_w x dst_h` (no letterbox) for global image-quality models.
pub(crate) fn resize_rgb_exact(rgb: &image::RgbImage, dst_w: u32, dst_h: u32) -> Option<Vec<u8>> {
    let (src_w, src_h) = rgb.dimensions();
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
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
    AI_RESIZER
        .with(|resizer| resizer.borrow_mut().resize(&source, &mut target, &options))
        .ok()?;
    Some(target.into_vec())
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
    /// Preprocesses an RGB image into the exact flat f32 input buffer required by the active aesthetic model.
    pub fn prepare_aesthetic_input(&self, rgb: &image::RgbImage) -> Option<Vec<f32>> {
        let (kind, _) = self.aesthetic.as_ref()?;
        match kind {
            AestheticKind::Nima => Self::prepare_nima_input(rgb),
            AestheticKind::ClipIqa => Self::prepare_clipiqa_input(rgb),
        }
    }

    /// Predicts aesthetic scores for a batch of preprocessed inputs using dynamic batching when supported,
    /// falling back per-item if the execution provider rejects dynamic batch dimensions.
    pub fn predict_aesthetic_scores_from_inputs(
        &self,
        inputs: &[Option<Vec<f32>>],
    ) -> Vec<Option<u8>> {
        let mut results = vec![None; inputs.len()];
        let Some((kind, session_mutex)) = self.aesthetic.as_ref() else {
            return results;
        };
        let valid: Vec<(usize, &Vec<f32>)> = inputs
            .iter()
            .enumerate()
            .filter_map(|(idx, item)| item.as_ref().map(|vec| (idx, vec)))
            .collect();
        if valid.is_empty() {
            return results;
        }
        if self.aesthetic_dynamic_batch && valid.len() > 1 {
            if let Some(batch_scores) = Self::run_aesthetic_batch(*kind, session_mutex, &valid) {
                for ((idx, _), score) in valid.iter().zip(batch_scores) {
                    results[*idx] = score;
                }
                return results;
            }
        }
        for (idx, data) in valid {
            results[idx] = Self::run_aesthetic_single(*kind, session_mutex, data);
        }
        results
    }

    fn run_aesthetic_batch(
        kind: AestheticKind,
        session_mutex: &Mutex<Session>,
        valid: &[(usize, &Vec<f32>)],
    ) -> Option<Vec<Option<u8>>> {
        let batch = valid.len();
        const EXPECTED_LEN: usize = 224 * 224 * 3;
        let mut flat = Vec::with_capacity(batch * EXPECTED_LEN);
        for (_, data) in valid {
            if data.len() != EXPECTED_LEN {
                return None;
            }
            flat.extend_from_slice(data);
        }
        let tensor = match kind {
            AestheticKind::Nima => Tensor::from_array(([batch, 224_usize, 224, 3], flat)).ok()?,
            AestheticKind::ClipIqa => {
                Tensor::from_array(([batch, 3_usize, 224, 224], flat)).ok()?
            }
        };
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
        let mut out = Vec::with_capacity(batch);
        for i in 0..batch {
            let slice = &values[i * stride..(i + 1) * stride];
            let score = match kind {
                AestheticKind::Nima => parse_nima_probs(slice),
                AestheticKind::ClipIqa => slice
                    .first()
                    .copied()
                    .filter(|v| v.is_finite())
                    .map(|v| clipiqa_to_score(v.clamp(0.0, 1.0))),
            };
            out.push(score);
        }
        Some(out)
    }

    fn run_aesthetic_single(
        kind: AestheticKind,
        session_mutex: &Mutex<Session>,
        data: &[f32],
    ) -> Option<u8> {
        let tensor = match kind {
            AestheticKind::Nima => {
                Tensor::from_array(([1_usize, 224, 224, 3], data.to_vec())).ok()?
            }
            AestheticKind::ClipIqa => {
                Tensor::from_array(([1_usize, 3, 224, 224], data.to_vec())).ok()?
            }
        };
        let mut session = session_mutex.lock().ok()?;
        let outputs = session.run(ort::inputs![tensor]).ok()?;
        if outputs.len() == 0 {
            return None;
        }
        let (_, values) = outputs[0].try_extract_tensor::<f32>().ok()?;
        match kind {
            AestheticKind::Nima => parse_nima_probs(values),
            AestheticKind::ClipIqa => values
                .first()
                .copied()
                .filter(|v| v.is_finite())
                .map(|v| clipiqa_to_score(v.clamp(0.0, 1.0))),
        }
    }

    /// Raw CLIP-IQA+ quality in `0..=1` (`[N, 3, 224, 224]` NCHW, CLIP mean/std).
    #[cfg(test)]
    pub fn predict_clip_iqa_raw(&self, rgb: &image::RgbImage) -> Option<f32> {
        match self.aesthetic.as_ref()? {
            (AestheticKind::ClipIqa, session_mutex) => {
                let input_data = Self::prepare_clipiqa_input(rgb)?;
                let tensor = Tensor::from_array(([1_usize, 3, 224, 224], input_data)).ok()?;
                let mut session = session_mutex.lock().ok()?;
                let outputs = session.run(ort::inputs![tensor]).ok()?;
                if outputs.len() == 0 {
                    return None;
                }
                let (_, values) = outputs[0].try_extract_tensor::<f32>().ok()?;
                let raw = *values.first()?;
                raw.is_finite().then(|| raw.clamp(0.0, 1.0))
            }
            _ => None,
        }
    }

    fn prepare_clipiqa_input(rgb: &image::RgbImage) -> Option<Vec<f32>> {
        const SIZE: usize = 224;
        const PLANE: usize = SIZE * SIZE;
        const MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
        const STD: [f32; 3] = [0.268_629_54, 0.261_302_6, 0.275_777_1];
        let resized = resize_rgb_exact(rgb, SIZE as u32, SIZE as u32)?;
        let mut input_data = vec![0.0_f32; 3 * PLANE];
        for (pixel_index, chunk) in resized.as_chunks::<3>().0.iter().enumerate() {
            for channel in 0..3 {
                input_data[channel * PLANE + pixel_index] =
                    (chunk[channel] as f32 / 255.0 - MEAN[channel]) / STD[channel];
            }
        }
        Some(input_data)
    }

    /// NIMA MobileNet ONNX (`[N, 224, 224, 3]` NHWC).
    fn prepare_nima_input(rgb: &image::RgbImage) -> Option<Vec<f32>> {
        let (resized, _) = resize_rgb_letterbox(rgb, 224, 224, 128)?;
        Some(
            resized
                .into_iter()
                .map(|px| (px as f32 / 127.5) - 1.0)
                .collect(),
        )
    }

    /// Detects human faces (UltraFace boxes, or SCRFD-10G boxes + eye landmarks).
    pub fn detect_faces(&self, rgb: &image::RgbImage) -> Vec<FaceBox> {
        match self.face_detector.as_ref() {
            Some((FaceDetectorKind::UltraFace, session_mutex)) => {
                Self::detect_faces_ultraface(session_mutex, rgb)
            }
            Some((FaceDetectorKind::Scrfd, session_mutex)) => {
                Self::detect_faces_scrfd(session_mutex, rgb)
            }
            None => Vec::new(),
        }
    }

    /// InsightFace SCRFD-10G (`[1, 3, 640, 640]` RGB `(px - 127.5) / 128`), strides 8/16/32,
    /// 2 anchors per cell, outputs ordered as scores ×3, bbox distances ×3, 5-point keypoints ×3.
    fn detect_faces_scrfd(session_mutex: &Mutex<Session>, rgb: &image::RgbImage) -> Vec<FaceBox> {
        const SIZE: usize = 640;
        const PLANE: usize = SIZE * SIZE;
        const STRIDES: [usize; 3] = [8, 16, 32];
        let Some((resized, mapping)) = resize_rgb_letterbox(rgb, SIZE as u32, SIZE as u32, 0)
        else {
            return Vec::new();
        };
        let mut input_data = vec![0.0_f32; 3 * PLANE];
        for (pixel_index, chunk) in resized.as_chunks::<3>().0.iter().enumerate() {
            input_data[pixel_index] = (chunk[0] as f32 - 127.5) / 128.0;
            input_data[PLANE + pixel_index] = (chunk[1] as f32 - 127.5) / 128.0;
            input_data[2 * PLANE + pixel_index] = (chunk[2] as f32 - 127.5) / 128.0;
        }
        let Ok(tensor) = Tensor::from_array(([1_usize, 3, SIZE, SIZE], input_data)) else {
            return Vec::new();
        };
        let Ok(mut session) = session_mutex.lock() else {
            return Vec::new();
        };
        let Ok(outputs) = session.run(ort::inputs![tensor]) else {
            return Vec::new();
        };
        if outputs.len() < 9 {
            return Vec::new();
        }

        let size = SIZE as f32;
        let mut candidates = Vec::new();
        for (level, &stride) in STRIDES.iter().enumerate() {
            let grid = SIZE / stride;
            let anchors = grid * grid * 2;
            let (Ok((_, scores)), Ok((_, boxes)), Ok((_, kps))) = (
                outputs[level].try_extract_tensor::<f32>(),
                outputs[3 + level].try_extract_tensor::<f32>(),
                outputs[6 + level].try_extract_tensor::<f32>(),
            ) else {
                return Vec::new();
            };
            if scores.len() != anchors || boxes.len() != anchors * 4 || kps.len() != anchors * 10 {
                return Vec::new();
            }
            let s = stride as f32;
            for idx in 0..anchors {
                let score = scores[idx];
                if !score.is_finite() || score < 0.50 {
                    continue;
                }
                let cell = idx / 2;
                let cx = (cell % grid) as f32 * s;
                let cy = (cell / grid) as f32 * s;
                let b = &boxes[idx * 4..idx * 4 + 4];
                let Some((x1, y1, x2, y2)) = mapping.map_box_to_source(
                    (cx - b[0] * s) / size,
                    (cy - b[1] * s) / size,
                    (cx + b[2] * s) / size,
                    (cy + b[3] * s) / size,
                ) else {
                    continue;
                };
                if x2 - x1 < 0.02 || y2 - y1 < 0.02 {
                    continue;
                }
                let k = &kps[idx * 10..idx * 10 + 10];
                let left_eye =
                    mapping.map_point_to_source((cx + k[0] * s) / size, (cy + k[1] * s) / size);
                let right_eye =
                    mapping.map_point_to_source((cx + k[2] * s) / size, (cy + k[3] * s) / size);
                let nose =
                    mapping.map_point_to_source((cx + k[4] * s) / size, (cy + k[5] * s) / size);
                let left_mouth =
                    mapping.map_point_to_source((cx + k[6] * s) / size, (cy + k[7] * s) / size);
                let right_mouth =
                    mapping.map_point_to_source((cx + k[8] * s) / size, (cy + k[9] * s) / size);
                let landmarks = match (left_eye, right_eye, nose, left_mouth, right_mouth) {
                    (Some(le), Some(re), Some(n), Some(lm), Some(rm)) => Some([le, re, n, lm, rm]),
                    _ => None,
                };
                candidates.push(FaceBox {
                    x1,
                    y1,
                    x2,
                    y2,
                    score,
                    left_eye,
                    right_eye,
                    landmarks,
                });
            }
        }
        nms_faces(candidates, 0.40, 16)
    }

    /// UltraFace RFB-320 (`[1, 3, 240, 320]` NCHW).
    fn detect_faces_ultraface(
        session_mutex: &Mutex<Session>,
        rgb: &image::RgbImage,
    ) -> Vec<FaceBox> {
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
                left_eye: None,
                right_eye: None,
                landmarks: None,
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
        // (eye index, x, y, w, h)
        let mut regions: Vec<(usize, f32, f32, f32, f32)> = Vec::new();
        match (face.left_eye, face.right_eye) {
            (Some(left), Some(right)) => {
                // SCRFD landmarks: eye width ≈ 0.55 × inter-ocular distance matches OCEC's eye-only
                // training crops. Score three scales per eye; the max keeps squints/small eyes from
                // being flagged as blinks while truly closed eyes stay low at every scale.
                let (lx, ly) = (left.0 * img_w as f32, left.1 * img_h as f32);
                let (rx, ry) = (right.0 * img_w as f32, right.1 * img_h as f32);
                let eye_dist = (rx - lx).hypot(ry - ly);
                for (eye, (ex, ey)) in [(lx, ly), (rx, ry)].into_iter().enumerate() {
                    for scale in [0.45_f32, 0.55, 0.65] {
                        let crop_w = (eye_dist * scale).max(10.0);
                        let crop_h = crop_w * 0.55;
                        regions.push((eye, ex - crop_w / 2.0, ey - crop_h / 2.0, crop_w, crop_h));
                    }
                }
            }
            _ => {
                regions.push((0, fx0 + fw * 0.12, fy0 + fh * 0.22, fw * 0.36, fh * 0.26));
                regions.push((1, fx0 + fw * 0.52, fy0 + fh * 0.22, fw * 0.36, fh * 0.26));
            }
        }
        let mut crops = Vec::with_capacity(regions.len());
        let mut crop_eyes = Vec::with_capacity(regions.len());
        for (eye, rx, ry, rw, rh) in regions {
            let x0 = (rx.floor() as i64).clamp(0, img_w.saturating_sub(1) as i64) as u32;
            let y0 = (ry.floor() as i64).clamp(0, img_h.saturating_sub(1) as i64) as u32;
            let w = (rw.ceil() as u32).min(img_w.saturating_sub(x0));
            let h = (rh.ceil() as u32).min(img_h.saturating_sub(y0));
            if w < 6 || h < 4 {
                continue;
            }
            crops.push(image::imageops::crop_imm(rgb, x0, y0, w, h).to_image());
            crop_eyes.push(eye);
        }
        if crops.is_empty() {
            return None;
        }
        let crop_probs = if crops.len() > 1 {
            self.predict_eye_patches_batch(&crops)
        } else {
            None
        }
        .unwrap_or_else(|| {
            crops
                .iter()
                .map(|crop| self.predict_eye_patch_open_prob(crop).unwrap_or(f32::NAN))
                .collect()
        });
        let mut per_eye = [f32::NAN; 2];
        for (eye, prob) in crop_eyes.into_iter().zip(crop_probs) {
            if prob.is_finite() && (per_eye[eye].is_nan() || prob > per_eye[eye]) {
                per_eye[eye] = prob;
            }
        }
        let probs = per_eye
            .into_iter()
            .filter(|prob| prob.is_finite())
            .collect::<Vec<_>>();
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

/// Maps CLIP-IQA+ KonIQ quality (`0..=1`, typical photos ~0.25–0.85) onto `0..=100`.
fn parse_nima_probs(probs: &[f32]) -> Option<u8> {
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

fn clipiqa_to_score(raw: f32) -> u8 {
    ((raw - 0.20) / 0.65 * 100.0).clamp(0.0, 100.0).round() as u8
}

/// Standard-only signatures stay `v1:` for backwards-compatible SQLite caches; any Pro model
/// switches to `v2:pro:` so Standard ↔ Pro switching triggers incremental recomputation.
fn format_model_signature(specs: &[ModelSpec]) -> String {
    if specs.is_empty() {
        return "v1:local-vision".into();
    }
    let ids = specs
        .iter()
        .map(|spec| spec.id)
        .collect::<Vec<_>>()
        .join("+");
    if specs.iter().all(|spec| spec.tier == AiTier::Standard) {
        format!("v1:{ids}")
    } else {
        format!("v2:pro:{ids}")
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
