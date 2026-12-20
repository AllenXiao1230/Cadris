mod commands;
mod core;
mod models;
#[cfg(test)]
mod tests;

use core::{
    ai::AiState,
    db::DbState,
    faces::FaceIdState,
    ingest::IngestState,
    midi::MidiState,
    protocol::{
        preview_source_for_token, read_preview_response_with_range, PreviewState, PROTOCOL_POOL,
    },
    secondary::{close_secondary_window, SecondaryDisplayManager},
    semantic::SemanticState,
    watcher::LibraryWatchState,
};
use tauri::{Manager, WindowEvent};

// Retain only the last Rust panic site locally, never the payload or library path.
// The release profile aborts on panic, so this must run before process termination.
fn install_panic_report(dir: std::path::PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if std::fs::create_dir_all(&dir).is_ok() {
            if let Ok(mut file) = std::fs::File::create(dir.join("last-panic.txt")) {
                let _ = writeln!(
                    file,
                    "Cadris {} {} unix={timestamp}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS
                );
                if let Some(site) = info.location() {
                    let name = site.file().rsplit(['/', '\\']).next().unwrap_or("unknown");
                    let _ = writeln!(file, "{name}:{}:{}", site.line(), site.column());
                }
            }
        }
        previous(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut updater_plugin = tauri_plugin_updater::Builder::new();
    if let Some(pubkey) = core::updater::updater_pubkey() {
        updater_plugin = updater_plugin.pubkey(pubkey);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(updater_plugin.build())
        .setup(|app| {
            if let Ok(dir) = app.path().app_log_dir() {
                install_panic_report(dir);
            }
            let models_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("cadris"))
                .join("models");
            app.manage(AiState::new(models_dir.clone()));
            app.manage(SemanticState::new(models_dir.join("semantic")));
            app.manage(FaceIdState::new(models_dir.join("faces")));
            Ok(())
        })
        .manage(DbState::default())
        .manage(LibraryWatchState::default())
        .manage(PreviewState::default())
        .manage(SecondaryDisplayManager::default())
        .manage(MidiState::default())
        .manage(IngestState::default())
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                let _ = close_secondary_window(window.app_handle());
            }
        })
        .register_asynchronous_uri_scheme_protocol("cadris-photo", |context, request, responder| {
            let token = request.uri().path().trim_start_matches('/').to_string();
            let origin = request
                .headers()
                .get(tauri::http::header::ORIGIN)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let range = request
                .headers()
                .get(tauri::http::header::RANGE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let ticket = context.app_handle().state::<DbState>().preview_ticket();
            let source = ticket.as_ref().ok().and_then(|_| {
                preview_source_for_token(
                    context.app_handle().state::<PreviewState>().inner(),
                    &token,
                )
            });
            PROTOCOL_POOL.spawn(move || {
                let _ticket = ticket;
                responder.respond(read_preview_response_with_range(
                    source,
                    origin.as_deref(),
                    range.as_deref(),
                ));
            });
        })
        .invoke_handler({
            let handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
                commands::library::scan_library,
                commands::library::close_library,
                commands::library::handoff_status,
                commands::library::search_library,
                commands::library::thumbnail_for,
                commands::library::watch_library,
                commands::library::analyze_assistance,
                commands::library::cached_assistance,
                commands::library::ai_model_status,
                commands::library::download_ai_models,
                commands::library::delete_ai_models,
                commands::library::resolve_library_folder,
                commands::library::semantic_model_status,
                commands::library::download_semantic_models,
                commands::library::delete_semantic_models,
                commands::library::index_semantic_library,
                commands::library::semantic_search_library,
                commands::library::semantic_index_count,
                commands::library::semantic_legacy_index_count,
                commands::library::find_similar_photos,
                commands::library::cluster_visual_similarity,
                commands::library::face_id_model_status,
                commands::library::download_face_id_model,
                commands::library::delete_face_id_model,
                commands::library::cluster_library_people,
                commands::library::list_library_people,
                commands::library::update_person_cluster,
                commands::library::merge_person_clusters,
                commands::library::suggest_semantic_tags,
                commands::library::compute_raw_histogram,
                commands::decisions::save_review_batch,
                commands::decisions::save_decisions_batch,
                commands::decisions::save_ratings_batch,
                commands::decisions::save_color_labels_batch,
                commands::decisions::save_photo_note,
                commands::decisions::save_keywords_batch,
                commands::decisions::save_iptc_batch,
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
                commands::tools::export_proofing_pack,
                commands::tools::copy_picks_to_folder,
                commands::tools::sync_xmp_sidecars,
                commands::tools::client_comparison,
                commands::tools::adopt_replies,
                commands::tools::delivery_progress,
                commands::tools::delivery_history,
                commands::tools::resume_delivery,
                commands::tools::pause_delivery,
                commands::tools::open_delivery_folder,
                commands::tools::client_feedback,
                commands::tools::import_external_decisions,
                commands::tools::reveal_in_file_manager,
                commands::tools::open_in_external_editor,
                commands::tools::preview_reviewed_items,
                commands::tools::sync_reviewed_items,
                commands::tools::open_reviewed_folder,
                commands::tools::native_sync_status,
                commands::tools::retry_native_sync,
                commands::tools::repair_native_sync,
                commands::tools::cache_status,
                commands::tools::set_cache_limit,
                commands::tools::clear_thumbnail_cache,
                commands::tools::export_report_file,
                commands::tools::check_app_update,
                commands::tools::install_app_update,
                commands::tools::open_release_url,
                commands::tools::open_secondary_display,
                commands::tools::close_secondary_display,
                commands::tools::sync_secondary_display,
                commands::tools::secondary_display_state,
                commands::tools::secondary_display_open,
                commands::tools::list_midi_ports,
                commands::tools::connect_midi_port,
                commands::tools::disconnect_midi_port,
                commands::tools::connected_midi_port,
                commands::ingest::list_ingest_directory_entries,
                commands::ingest::create_ingest_subfolder,
                commands::ingest::ingest_preview_url,
                commands::ingest::list_ingest_planned_files,
                commands::ingest::list_ingest_volumes,
                commands::ingest::scan_ingest_sources,
                commands::ingest::preview_ingest_plan,
                commands::ingest::compare_clock_sync_shots,
                commands::ingest::list_pending_ingests,
                commands::ingest::preview_ingest_recovery,
                commands::ingest::list_backup_history,
                commands::ingest::export_backup_checklist,
                commands::ingest::check_backup_copies,
                commands::ingest::resume_ingest_job,
                commands::ingest::forget_pending_ingest,
                commands::ingest::start_ingest_job,
                commands::ingest::retry_failed_ingest,
                commands::ingest::cancel_ingest_job,
                commands::ingest::eject_ingest_volume,
                commands::ingest::export_ingest_report
            ];
            move |invoke| {
                let permitted = match invoke.message.webview().label() {
                    "main" => true,
                    "secondary-loupe" => matches!(
                        invoke.message.command(),
                        "thumbnail_for" | "secondary_display_state"
                    ),
                    _ => false,
                };
                permitted && handler(invoke)
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
