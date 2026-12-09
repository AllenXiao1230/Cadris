mod commands;
mod core;
mod models;
#[cfg(test)]
mod tests;

use core::{
    ai::AiState,
    db::DbState,
    protocol::{preview_source_for_token, read_preview_response, PreviewState, PROTOCOL_POOL},
    watcher::LibraryWatchState,
};
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let models_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("cadris"))
                .join("models");
            app.manage(AiState::new(models_dir));
            Ok(())
        })
        .manage(DbState::default())
        .manage(LibraryWatchState::default())
        .manage(PreviewState::default())
        .register_asynchronous_uri_scheme_protocol("cadris-photo", |context, request, responder| {
            let token = request.uri().path().trim_start_matches('/').to_string();
            let source = preview_source_for_token(
                context.app_handle().state::<PreviewState>().inner(),
                &token,
            );
            PROTOCOL_POOL.spawn(move || {
                responder.respond(read_preview_response(source));
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::library::scan_library,
            commands::library::search_library,
            commands::library::thumbnail_for,
            commands::library::watch_library,
            commands::library::analyze_assistance,
            commands::library::cached_assistance,
            commands::library::ai_model_status,
            commands::library::download_ai_models,
            commands::library::delete_ai_models,
            commands::library::resolve_library_folder,
            commands::decisions::save_decisions_batch,
            commands::decisions::save_ratings_batch,
            commands::decisions::save_color_labels_batch,
            commands::decisions::save_photo_note,
            commands::decisions::decision_history,
            commands::decisions::restore_history_entry,
            commands::decisions::burst_best_frames,
            commands::decisions::save_burst_best_frame,
            commands::sessions::resume_review_session,
            commands::sessions::update_review_session,
            commands::sessions::create_review_snapshot,
            commands::sessions::review_snapshots,
            commands::sessions::merge_review_snapshot,
            commands::sessions::decision_migration_conflicts,
            commands::sessions::resolve_decision_migration,
            commands::tools::export_decisions,
            commands::tools::copy_picks_to_folder,
            commands::tools::sync_xmp_sidecars,
            commands::tools::import_external_decisions,
            commands::tools::reveal_in_file_manager,
            commands::tools::open_in_external_editor,
            commands::tools::native_sync_status,
            commands::tools::retry_native_sync,
            commands::tools::repair_native_sync,
            commands::tools::cache_status,
            commands::tools::set_cache_limit,
            commands::tools::clear_thumbnail_cache
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
