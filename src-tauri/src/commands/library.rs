use crate::{
    commands::run_blocking,
    core::{
        ai::{AiState, AiTier},
        assistance::{
            analyze_library_assistance_with_semantic, ensure_face_embeddings_for_library,
            load_cached_library_assistance,
        },
        db::{search_index, DbState},
        faces::{
            cluster_library_people as cluster_people_impl, list_library_people as list_people_impl,
            merge_person_clusters as merge_people_impl,
            update_person_cluster as update_person_impl, FaceIdState,
        },
        protocol::{evict_preview_outside_root, register_preview_source, PreviewState},
        raw_engine::compute_raw_sensor_histogram,
        scan::scan_library_worker,
        semantic::{
            cluster_library_visual_similarity, find_similar_library_photos,
            index_library_semantics, library_legacy_semantic_index_count,
            library_semantic_index_count, search_library_semantics,
            suggest_semantic_tags_for_photos, SemanticState,
        },
        thumbnails::{
            acquire_thumbnail_slot, build_thumbnail_with_refresh, cache_mime_for_path,
            original_image_source, original_video_source, ForegroundThumbnailGuard,
        },
        watcher::{start_watching, LibraryWatchState},
    },
    models::{
        AiModelStatus, AssistanceResult, FaceClusterResult, FaceIdModelStatus,
        PersonClusterSummary, Photo, PreviewSource, RawHistogramData, SemanticIndexResult,
        SemanticModelStatus, SemanticSearchMatch, SemanticTagSuggestion, ThumbnailVariant,
        VisualSimilarityCluster,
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
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root = PathBuf::from(root);
        let variant = ThumbnailVariant::parse(&variant)?;
        let profile = profile
            .as_deref()
            .filter(|value| matches!(*value, "speed" | "balanced" | "quality"))
            .unwrap_or("balanced");
        let _slot = acquire_thumbnail_slot();
        let _foreground_guard = ForegroundThumbnailGuard::enter();
        let cache_only = cache_only.unwrap_or(false);
        let result = (|| -> Result<Option<String>, String> {
            if let Some(video_source) = original_video_source(&root, &relative_path)? {
                return register_preview_source(&preview_state, video_source).map(Some);
            }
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
                Some(&preview_state),
                refresh.unwrap_or(false),
            )?
            else {
                return Ok(None);
            };
            let path_buf = PathBuf::from(path);
            let mime = cache_mime_for_path(&path_buf);
            register_preview_source(
                &preview_state,
                PreviewSource {
                    path: path_buf,
                    mime,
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
        let db = db.begin_scan(Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || {
        let root = PathBuf::from(root);
        db.with_manifest(&root, |connection, _| search_index(connection, &query))
    })
    .await
}

#[tauri::command]
pub fn watch_library(
    db: State<'_, DbState>,
    app: tauri::AppHandle,
    watch_state: State<'_, LibraryWatchState>,
    root: String,
) -> Result<(), String> {
    let _task = db.task(Path::new(&root))?;
    start_watching(app, watch_state.inner(), &root)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn analyze_assistance(
    app: tauri::AppHandle,
    db: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    semantic_state: State<'_, SemanticState>,
    face_id_state: State<'_, FaceIdState>,
    root: String,
    relative_paths: Vec<String>,
    tier: Option<String>,
    include_semantic: Option<bool>,
) -> Result<Vec<AssistanceResult>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    let ai_state = ai_state.inner().clone();
    let semantic_state = semantic_state.inner().clone();
    let face_id_state = face_id_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    let include_semantic = include_semantic.unwrap_or(true);
    run_blocking(move || {
        analyze_library_assistance_with_semantic(
            Path::new(&root),
            relative_paths,
            Some(&ai_state),
            tier,
            Some(&semantic_state),
            include_semantic,
            Some(&face_id_state),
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
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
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
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || library_semantic_index_count(Path::new(&root), &db)).await
}

#[tauri::command]
pub async fn semantic_legacy_index_count(
    db: State<'_, DbState>,
    root: String,
) -> Result<usize, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || library_legacy_semantic_index_count(Path::new(&root), &db)).await
}

#[tauri::command]
pub async fn find_similar_photos(
    db: State<'_, DbState>,
    semantic_state: State<'_, SemanticState>,
    root: String,
    relative_path: String,
    limit: Option<usize>,
    min_similarity: Option<f32>,
) -> Result<Vec<SemanticSearchMatch>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || {
        find_similar_library_photos(
            Path::new(&root),
            &relative_path,
            limit.unwrap_or(100),
            min_similarity,
            &semantic_state,
            &db,
        )
    })
    .await
}

#[tauri::command]
pub async fn cluster_visual_similarity(
    db: State<'_, DbState>,
    semantic_state: State<'_, SemanticState>,
    root: String,
    threshold: f32,
) -> Result<Vec<VisualSimilarityCluster>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || {
        cluster_library_visual_similarity(Path::new(&root), threshold, &semantic_state, &db)
    })
    .await
}

#[tauri::command]
pub async fn face_id_model_status(
    face_id_state: State<'_, FaceIdState>,
) -> Result<FaceIdModelStatus, String> {
    let face_id_state = face_id_state.inner().clone();
    run_blocking(move || Ok(face_id_state.status())).await
}

#[tauri::command]
pub async fn download_face_id_model(
    app: tauri::AppHandle,
    face_id_state: State<'_, FaceIdState>,
) -> Result<FaceIdModelStatus, String> {
    let face_id_state = face_id_state.inner().clone();
    run_blocking(move || face_id_state.download_model(&app)).await
}

#[tauri::command]
pub async fn delete_face_id_model(
    face_id_state: State<'_, FaceIdState>,
) -> Result<FaceIdModelStatus, String> {
    let face_id_state = face_id_state.inner().clone();
    run_blocking(move || face_id_state.delete_model()).await
}

#[tauri::command]
pub async fn cluster_library_people(
    db: State<'_, DbState>,
    ai_state: State<'_, AiState>,
    face_id_state: State<'_, FaceIdState>,
    root: String,
    tier: Option<String>,
    threshold: Option<f32>,
) -> Result<FaceClusterResult, String> {
    let db = db.task(std::path::Path::new(&root))?;
    let ai_state = ai_state.inner().clone();
    let face_id_state = face_id_state.inner().clone();
    let tier = AiTier::parse(tier.as_deref());
    run_blocking(move || {
        let root_path = Path::new(&root);
        let _ = ensure_face_embeddings_for_library(
            root_path,
            &db,
            Some(&ai_state),
            tier,
            &face_id_state,
        )?;
        cluster_people_impl(root_path, &db, threshold)
    })
    .await
}

#[tauri::command]
pub async fn list_library_people(
    db: State<'_, DbState>,
    root: String,
) -> Result<Vec<PersonClusterSummary>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || list_people_impl(Path::new(&root), &db)).await
}

#[tauri::command]
pub async fn update_person_cluster(
    db: State<'_, DbState>,
    root: String,
    person_id: i64,
    name: Option<String>,
    is_vip: Option<bool>,
) -> Result<Vec<PersonClusterSummary>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || update_person_impl(Path::new(&root), &db, person_id, name, is_vip)).await
}

#[tauri::command]
pub async fn merge_person_clusters(
    db: State<'_, DbState>,
    root: String,
    target_id: i64,
    source_ids: Vec<i64>,
) -> Result<Vec<PersonClusterSummary>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    run_blocking(move || merge_people_impl(Path::new(&root), &db, target_id, source_ids)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn suggest_semantic_tags(
    db: State<'_, DbState>,
    semantic_state: State<'_, SemanticState>,
    root: String,
    relative_paths: Vec<String>,
    vocabulary: Vec<String>,
    threshold: Option<f32>,
    max_tags: Option<usize>,
) -> Result<Vec<SemanticTagSuggestion>, String> {
    let db = db.task(std::path::Path::new(&root))?;
    let semantic_state = semantic_state.inner().clone();
    run_blocking(move || {
        suggest_semantic_tags_for_photos(
            Path::new(&root),
            relative_paths,
            vocabulary,
            threshold,
            max_tags,
            &semantic_state,
            &db,
        )
    })
    .await
}

#[tauri::command]
pub async fn compute_raw_histogram(
    db: State<'_, DbState>,
    root: String,
    relative_path: String,
) -> Result<RawHistogramData, String> {
    let _task = db.task(Path::new(&root))?;
    run_blocking(move || compute_raw_sensor_histogram(Path::new(&root), &relative_path)).await
}

#[tauri::command]
pub async fn handoff_status(
    db: tauri::State<'_, DbState>,
    root: String,
    auto_xmp: Option<bool>,
) -> Result<crate::core::handoff::Status, String> {
    let task = db.task(Path::new(&root))?;
    run_blocking(move || crate::core::handoff::status(&task, Path::new(&root), auto_xmp)).await
}
#[tauri::command]
pub async fn close_library(
    root: String,
    device: Option<String>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    use tauri::Manager;
    run_blocking(move || {
        let db = app.state::<DbState>();
        if let Some(label) = device {
            let root = Path::new(&root);
            db.task(root)?.with_manifest(root, |c, _| {
                c.execute(
                    "UPDATE session_options SET device=?1",
                    [label
                        .chars()
                        .filter(|ch| !ch.is_control())
                        .take(32)
                        .collect::<String>()],
                )
                .map_err(|e| e.to_string())?;
                Ok(())
            })?;
        }
        db.close_library(Path::new(&root), || {
            app.state::<LibraryWatchState>().stop()?;
            crate::core::protocol::clear_preview_sources(&app.state::<PreviewState>());
            Ok(())
        })
    })
    .await
}
