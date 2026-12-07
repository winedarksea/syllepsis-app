//! Tauri app library: registers state, plugins, and all IPC commands.

pub mod book_lock;
pub mod book_mutex_gate;
pub mod book_watcher;
pub mod commands;
pub mod local_ai;
// No `onnx` on Android (Cargo.toml target split), so there is no embedding model to provision.
#[cfg(not(target_os = "android"))]
mod model_bootstrap;
pub mod pin_session;
pub mod search_api_config;
pub mod secrets;
pub mod server;
pub mod state;

use commands::{
    book::*, categories::*, cloud_llm::*, commentary::*, config::*, duplicate_review::*,
    lifecycle::*, llm::*, local_ai::*, merge::*, merge_unify_llm::*, notes::*, pack::*, pinlock::*,
    placement::*, plugins::*, publish::*, search::*, serve::*, spatial::*, style_cards::*, sync::*,
    text_import::*, text_import_llm::*,
};
use state::AppState;
use tauri::{Emitter, Manager};

/// Supply Rustls with the Android application context before any HTTPS request runs.
///
/// reqwest uses `rustls-platform-verifier` on Android, which needs this context to consult the
/// device trust store. Without it, HTTPS requests made by the native backend fail after OAuth
/// returns to the loopback callback.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_syllepsis_app_MainActivity_nativeInitializeTlsVerifier(
    mut unowned_environment: jni::EnvUnowned<'_>,
    _activity: jni::objects::JObject<'_>,
    application_context: jni::objects::JObject<'_>,
) {
    match unowned_environment
        .with_env(|environment| {
            rustls_platform_verifier::android::init_with_env(environment, application_context)
        })
        .into_outcome()
    {
        jni::Outcome::Ok(()) => {}
        jni::Outcome::Err(error) => {
            tracing::error!("initialize Android TLS certificate verifier: {error}");
        }
        jni::Outcome::Panic(_) => {
            tracing::error!("initialize Android TLS certificate verifier panicked");
        }
    }
}

/// Initialize tracing so "fancier" operations (LLM calls, search) log to the console in
/// `tauri dev`. Defaults to `info` in debug builds and `warn` in release; override with `RUST_LOG`.
fn init_tracing() {
    use tracing_subscriber::EnvFilter;
    let default_level = if cfg!(debug_assertions) {
        "info"
    } else {
        "warn"
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(format!(
            "syllepsis_core={default_level},syllepsis_tauri_lib={default_level}"
        ))
    });
    // `try_init` is idempotent-friendly: ignore the error if a subscriber is already set.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .try_init();
}

/// Emitted as `{ book_root, note_id }` after the embedding lane writes a note's sidecar, so views
/// that depend on embeddings (related notes, overlap checks) refetch instead of polling.
pub const NOTE_EMBEDDED_EVENT: &str = "note-embedded";

#[derive(Clone, serde::Serialize)]
struct NoteEmbeddedPayload {
    book_root: String,
    note_id: String,
}

fn install_note_embedded_listener(app: &tauri::AppHandle) {
    let listener_app = app.clone();
    app.state::<AppState>()
        .local_ai
        .set_note_embedded_listener(move |event| {
            // The new vectors change graph layouts and related-note scores. The worker writes
            // sidecars through its own book, so the open book's store cannot see them.
            listener_app.state::<AppState>().invalidate_derived_caches(
                state::CacheScope::for_note_ids([event.note_id.as_str()]),
            );
            let payload = NoteEmbeddedPayload {
                book_root: event.book_root.display().to_string(),
                note_id: event.note_id.clone(),
            };
            if let Err(error) = listener_app.emit(NOTE_EMBEDDED_EVENT, payload) {
                tracing::warn!(error = %error, "failed to emit note-embedded");
            }
        });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        // Registered only for its scope, which the dialog plugin extends with each picked path;
        // capabilities grant no `fs:` permission, so the webview cannot call fs commands.
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init());
    // Auto-updater + relaunch: desktop only (no mobile backend).
    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_process::init());
    }
    // Biometric/device-credential gate for PIN-lock's "remember on this device" unlock: mobile
    // only (no desktop backend — see the Cargo.toml comment on this dependency).
    #[cfg(mobile)]
    {
        builder = builder.plugin(tauri_plugin_biometric::init());
    }
    builder
        .manage(AppState::default())
        .manage(commands::text_import::ImportDuplicateCheckScope::default())
        .setup(|app| {
            commands::text_import::install_picked_file_allowlist(app.handle());
            // Discover and load WASM plugins once at startup, then share them as app state.
            let (builtin_dir, user_dir) = commands::plugins::plugin_dirs(app.handle());
            let prefs_path = app
                .path()
                .app_data_dir()
                .map(|d| d.join("plugin_prefs.json"))
                .unwrap_or_default();
            let runtime = commands::plugins::PluginRuntime::load(builtin_dir, user_dir, prefs_path);
            app.manage(runtime);
            if let Ok(app_data_dir) = app.path().app_data_dir() {
                app.state::<AppState>()
                    .local_ai
                    .configure_preferences_path(app_data_dir.join("local-ai-device-policy.json"));
            }
            install_note_embedded_listener(app.handle());
            commands::sync::start_managed_cloud_auto_sync(app.handle().clone());
            commands::pinlock::start_pin_session_relock_poll(app.handle().clone());
            #[cfg(not(target_os = "android"))]
            {
                // Model provisioning never blocks launch: a model that fails to install shows as
                // not installed and the user can download it from the models view.
                if let Err(error) = model_bootstrap::provision_default_embedding_model(app.handle())
                {
                    tracing::error!(error = %error, "embedding model provisioning failed");
                }
                if let Err(error) = model_bootstrap::provision_bundled_local_llm(app.handle()) {
                    tracing::error!(error = %error, "local LLM provisioning failed");
                }
            }
            // Start the search API server if it was enabled when the app was last quit.
            if let Ok(app_data_dir) = app.path().app_data_dir() {
                let mut cfg = search_api_config::SearchApiConfig::load(&app_data_dir);
                if cfg.enabled {
                    let app_handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let state = app_handle.state::<AppState>();
                        let mut running_server = state.search_api_server.lock().await;
                        // A failed start records the API as off, so settings never claim it runs.
                        match commands::serve::start_or_record_disabled(
                            app_handle.clone(),
                            &app_data_dir,
                            &mut cfg,
                        ) {
                            Ok(handle) => {
                                running_server.replace(handle);
                            }
                            Err(e) => {
                                tracing::warn!("search API failed to start on boot: {e}");
                            }
                        }
                    });
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // book lifecycle
            get_version,
            get_build_info,
            open_book,
            create_book,
            create_book_in_parent,
            list_tracked_books,
            forget_tracked_book,
            // book config / settings
            get_book_config,
            update_privacy_config,
            update_sync_config,
            update_search_config,
            update_cleanup_config,
            update_llm_config,
            update_embedding_config,
            update_publish_config,
            get_local_ai_device_policy,
            update_local_ai_device_policy,
            // notes
            book_view,
            unsorted_notes,
            get_note,
            render_note_markdown,
            note_neighbors,
            list_notes,
            note_load_issues,
            create_note,
            update_note,
            set_prior,
            fork_note,
            delete_note,
            export_markdown,
            export_html,
            export_markdown_to_file,
            book_stats,
            import_asset,
            import_image_object,
            asset_data,
            create_drawing,
            save_drawing_svg,
            read_drawing_svg,
            read_table_data,
            save_table_data,
            note_token_count,
            note_embedding_details,
            merge_notes,
            prepare_merge,
            commit_merge,
            resolve_note_link,
            split_note,
            insert_note_after,
            add_note_category,
            placement_suggestions,
            set_note_workflow_status,
            list_commentary,
            get_commentary,
            create_commentary,
            update_commentary,
            apply_commentary,
            dismiss_commentary,
            pin_commentary,
            // categories
            all_categories,
            create_category,
            delete_category,
            category_embedding_stats,
            // search & embeddings
            search,
            related_notes,
            embedding_diagnostics,
            overlap_candidates,
            duplicate_review_queue,
            dismiss_duplicate_pair,
            link_duplicate_pair,
            local_ai_status,
            enqueue_all_stale_embeddings,
            note_editing_finished,
            graph_analysis,
            search_across_books,
            // llm
            llm_status,
            llm_route_statuses,
            cloud_llm_provider_descriptors,
            save_cloud_llm_provider_settings,
            clear_cloud_llm_provider_settings,
            test_cloud_llm_provider_connection,
            list_cloud_llm_provider_models,
            enqueue_llm_job,
            list_llm_jobs,
            list_all_llm_jobs,
            get_llm_job,
            dismiss_llm_job_result,
            cancel_llm_job,
            builtin_model_manifests,
            builtin_model_cache_statuses,
            download_builtin_model,
            // sync (Phase 4)
            sync_to_folder,
            sync_status,
            sync_provider_descriptors,
            git_status,
            git_init,
            git_stage_commit,
            git_push,
            git_pull,
            start_file_watch,
            stop_file_watch,
            sync_activity,
            operational_activity_summary,
            note_sync_activity,
            cloud_sync_provider_descriptors,
            cloud_sync_provider_statuses,
            connect_cloud_sync_provider,
            disconnect_cloud_sync_provider,
            activate_cloud_sync_provider,
            list_cloud_books,
            upload_book_to_cloud,
            open_cloud_book,
            sync_managed_cloud_now,
            delete_current_book,
            // spatial worlds (Phase 5)
            list_worlds,
            create_image_world,
            world_deletion_impact,
            delete_world,
            world_overlay,
            world_backdrop,
            location_lookup,
            set_location_lookup_entry,
            resolve_location,
            // privacy & lifecycle (Phase 6)
            policy_overview,
            set_note_private,
            set_note_hidden,
            set_note_exclude_from_search,
            set_note_exclude_from_publish,
            set_note_archived,
            set_note_lock,
            cancel_note_unlock_request,
            note_unlock_effective_at,
            set_category_private,
            set_category_hidden,
            set_category_hide_tagged_notes,
            category_tagged_note_count,
            category_hidden_note_count,
            set_category_exclude_from_search,
            set_category_exclude_from_publish,
            request_deletion,
            restore_note,
            purge_expired,
            purge_all_trash,
            delete_image_object_now,
            // PIN-locked notes
            get_pin_lock_status,
            set_book_pin,
            unlock_book,
            unlock_book_with_device_credential,
            lock_book_now,
            change_book_pin,
            remove_book_pin,
            set_pin_hint,
            set_note_pin_locked,
            // knowledge packs (Phase 6)
            export_pack,
            read_pack_manifest,
            preview_pack,
            import_pack,
            import_pack_as_book,
            // text import
            read_text_import_file,
            preview_text_import,
            commit_text_import,
            suggest_text_import_categories,
            check_text_import_duplicates,
            cancel_text_import_duplicate_checks,
            chunk_text_import_for_llm,
            enqueue_import_llm_chunk,
            get_import_llm_job,
            list_import_llm_jobs,
            clear_import_llm_jobs,
            cancel_import_llm_job,
            // merge preview AI unify drafts
            enqueue_merge_unify_job,
            get_merge_unify_job,
            cancel_merge_unify_job,
            discard_merge_unify_job,
            // plugins (WASM)
            list_plugins,
            set_plugin_enabled,
            install_user_plugin,
            run_render_plugin,
            preview_plugin_import,
            // publishing & serving (Phase 6)
            publish_site,
            refresh_private_gitignore,
            // local search API
            search_api_status,
            set_search_api_enabled,
            regenerate_search_api_token,
            // style cards
            list_style_cards,
            save_style_card,
            delete_style_card,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Syllepsis");
}
