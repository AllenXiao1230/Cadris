use crate::{
    commands::run_blocking,
    core::{
        ai::{AiState, AiTier},
        assistance::{analyze_library_assistance, load_cached_library_assistance},
        db::{search_index, DbState},
        protocol::{evict_preview_outside_root, register_preview_source, PreviewState},
        scan::scan_library_worker,
        semantic::{
            index_library_semantics, library_semantic_index_count, search_library_semantics,
            SemanticState,
        },
        thumbnails::{
            build_thumbnail_with_refresh, original_image_source, ForegroundThumbnailGuard,
            THUMBNAIL_POOL,
        },
        watcher::{start_watching, LibraryWatchState},
    },
    models::{
        AiModelStatus, AssistanceResult, Photo, PreviewSource, SemanticIndexResult,
        SemanticModelStatus, SemanticSearchMatch, ThumbnailVariant,
    },
};
use std::path::{Path, PathBuf};
use tauri::State;

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn thumbnail_for(
    preview_state: State<'_, PreviewState>,
    db: State<'_, DbState>,
    root: String,
    relative_path: String,
    variant: String,
    profile: Option<String>,
    cache_only: Option<bool>,
    refresh: Option<bool>,
) -> Result<Option<String>, String> {
    let preview_state = preview_state.inner().clone();
    let db = db.inner().clone();
    run_blocking(move || {
        let root = PathBuf::from(root);
        let variant = ThumbnailVariant::parse(&variant)?;
        let profile = profile
            .as_deref()
            .filter(|value| matches!(*value, "speed" | "balanced" | "quality"))
            .unwrap_or("balanced");
        THUMBNAIL_POOL.install(|| {
            let _foreground_guard = ForegroundThumbnailGuard::enter();
            let cache_only = cache_only.unwrap_or(false);
            let result = (|| -> Result<Option<String>, String> {
                if matches!(variant, ThumbnailVariant::Original) {
                    if let Some(source) = original_image_source(&root, &relative_path)? {
                        return register_preview_source(&preview_state, source).map(Some);
                    }
                }
                let Some(path) = build_thumbnail_with_refresh(
                    &root,
                    &relative_path,
                    variant,
                    profile,
                    cache_only,
                    Some(&db),
                    refresh.unwrap_or(false),
                )?
                else {
                    return Ok(None);
                };
                register_preview_source(
                    &preview_state,
                    PreviewSource {
                        path: PathBuf::from(path),
                        mime: variant.cache_mime(),
                    },
                )
                .map(Some)
            })();
            match &result {
                Ok(Some(_)) => db.clear_preview_failure(&root, &relative_path),
                Ok(None) if !cache_only => {
                    db.record_preview_failure(&root, &relative_path, "沒有可用的本機預覽來源")
                }
                Ok(None) => (),
                Err(error) => db.record_preview_failure(&root, &relative_path, error),
            }
            result
        })
    })
    .await
}

#[tauri::command]
pub async fn scan_library(
    app: tauri::AppHandle,
    preview_state: State<'_, PreviewState>,
    db: State<'_, DbState>,
    root: String,
    profile: Option<String>,
) -> Result<Vec<Photo>, String> {
    let preview_state = preview_state.inner().clone();
    let db = db.inner().clone();
    let profile = match profile.as_deref() {
        Some("speed") => "speed",
        Some("quality") => "quality",
        _ => "balanced",
    };
    run_blocking(move || {
        evict_preview_outside_root(&preview_state, Path::new(&root));
        scan_library_worker(app, db, root, profile)
    })
    .await
}

#[tauri::command]
pub async fn search_library(
    db: State<'_, DbState>,
    root: String,
    query: String,
) -> Result<Vec<String>, String> {
    let db = db.inner().clone();
    run_blocking(move || {
        let root = PathBuf::from(root);
        db.with_manifest(&root, |connection, _| search_index(connection, &query))
    })
    .await
}

#[tauri::command]
pub fn watch_library(
    app: tauri::AppHandle,
    watch_state: State<'_, LibraryWatchState>,
    root: String,
) -> Result<(), String> {
    start_watching(app, watch_state.inner(), &root)
}

#[tauri::command]
pub async fn analyze_assistance(
    app: tauri::AppHandle,
    db: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    root: String,
    relative_paths: Vec<String>,
    tier: Option<String>,
) -> Result<Vec<AssistanceResult>, String> {
    let db = db.inner().clone();
    let ai_state = ai_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    run_blocking(move || {
        analyze_library_assistance(
            Path::new(&root),
            relative_paths,
            Some(&ai_state),
            tier,
            Some(&db),
            Some(&app),
        )
    })
    .await
}

#[tauri::command]
pub async fn cached_assistance(
    db: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    root: String,
    tier: Option<String>,
) -> Result<Vec<AssistanceResult>, String> {
    let db = db.inner().clone();
    let ai_state = ai_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    run_blocking(move || {
        load_cached_library_assistance(Path::new(&root), &db, Some(&ai_state), tier)
    })
    .await
}

#[tauri::command]
pub async fn ai_model_status(
    ai_state: State<'_, AiState>,
    tier: Option<String>,
) -> Result<AiModelStatus, String> {
    let ai_state = ai_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    run_blocking(move || Ok(ai_state.status(tier))).await
}

#[tauri::command]
pub async fn download_ai_models(
    app: tauri::AppHandle,
    ai_state: State<'_, AiState>,
    tier: Option<String>,
) -> Result<AiModelStatus, String> {
    let ai_state = ai_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    run_blocking(move || ai_state.download_models(&app, tier)).await
}

#[tauri::command]
pub async fn delete_ai_models(
    ai_state: State<'_, AiState>,
    tier: Option<String>,
) -> Result<AiModelStatus, String> {
    let ai_state = ai_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    run_blocking(move || ai_state.delete_models(tier)).await
}

pub(crate) fn resolve_library_folder_impl(path: &Path) -> Result<String, String> {
    let target = if path.is_dir() {
        path.to_path_buf()
    } else if path.is_file() {
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| "無法取得檔案所屬資料夾".to_string())?
    } else {
        return Err("拖放的項目不是可讀取的資料夾或影像檔案".into());
    };
    if !target.is_dir() {
        return Err("選取的位置不是資料夾".into());
    }
    Ok(target.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn resolve_library_folder(path: String) -> Result<String, String> {
    run_blocking(move || resolve_library_folder_impl(Path::new(&path))).await
}

#[tauri::command]
pub async fn semantic_model_status(
    semantic_state: State<'_, SemanticState>,
) -> Result<SemanticModelStatus, String> {
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || Ok(semantic_state.status())).await
}

#[tauri::command]
pub async fn download_semantic_models(
    app: tauri::AppHandle,
    semantic_state: State<'_, SemanticState>,
) -> Result<SemanticModelStatus, String> {
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || semantic_state.download_models(&app)).await
}

#[tauri::command]
pub async fn delete_semantic_models(
    semantic_state: State<'_, SemanticState>,
) -> Result<SemanticModelStatus, String> {
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || semantic_state.delete_models()).await
}

#[tauri::command]
pub async fn index_semantic_library(
    app: tauri::AppHandle,
    db: State<'_, DbState>,
    semantic_state: State<'_, SemanticState>,
    root: String,
    relative_paths: Vec<String>,
) -> Result<SemanticIndexResult, String> {
    let db = db.inner().clone();
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || {
        index_library_semantics(
            Path::new(&root),
            relative_paths,
            &semantic_state,
            &db,
            Some(&app),
        )
    })
    .await
}

#[tauri::command]
pub async fn semantic_search_library(
    db: State<'_, DbState>,
    semantic_state: State<'_, SemanticState>,
    root: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let db = db.inner().clone();
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || {
        search_library_semantics(
            Path::new(&root),
            &query,
            limit.unwrap_or(200),
            &semantic_state,
            &db,
        )
    })
    .await
}

#[tauri::command]
pub async fn semantic_index_count(db: State<'_, DbState>, root: String) -> Result<usize, String> {
    let db = db.inner().clone();
    run_blocking(move || library_semantic_index_count(Path::new(&root), &db)).await
}
