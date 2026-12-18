//! Tauri app library: registers state, plugins, and all IPC commands.

#[cfg(target_os = "android")]
mod android_device_conditions;
#[cfg(target_os = "android")]
mod android_memory_trim;
#[cfg(target_os = "android")]
mod android_secure_vault_backend;
pub mod book_lock;
pub mod book_lock_timing;
pub mod book_mutex_gate;
pub mod book_watcher;
pub mod commands;
#[cfg(test)]
pub(crate) mod git_test_support;
pub mod local_ai;
pub mod logging;
pub mod note_open_history;
// Desktop installs the embedder from the app bundle; phones download it under conditions
// (model_provisioning_runner).
#[cfg(not(target_os = "android"))]
mod model_bootstrap;
pub mod model_provisioning;
// Every build with the ONNX runtime: all but non-aarch64 Android (Cargo.toml target split).
#[cfg(any(not(target_os = "android"), target_arch = "aarch64"))]
pub mod model_provisioning_runner;
// Same targets as the runner: its only callers are model_bootstrap and the runner.
pub mod perf_config;
pub mod pin_session;
#[cfg(any(not(target_os = "android"), target_arch = "aarch64"))]
mod retired_model_caches;
pub mod search_api_config;
pub mod secrets;
mod secrets_redacted_debug;
pub mod server;
pub mod state;

use commands::{
    book::*, book_cover::*, categories::*, cloud_llm::*, commentary::*, config::*, diagnostics::*,
    duplicate_review::*, embedding_memory_probe::*, export::*, image_import::*,
    import_recovery_copy::*, lifecycle::*, llm::*, local_ai::*, merge::*, merge_unify_llm::*,
    note_listings::*, notebox_badges::*, notes::*, pack::*, pinlock::*, placement::*,
    platform_books_folder::*, plugins::*, publish::*, search::*, search_api_overview::*, serve::*,
    spatial::*, style_cards::*, sync::*, table_data::*, tasks::*, text_import::*,
    text_import_llm::*,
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

/// Emitted as `{ book_root, note_id }` after the embedding lane writes a note's sidecar, so views
/// that depend on embeddings (related notes, overlap checks) refetch instead of polling.
pub const NOTE_EMBEDDED_EVENT: &str = "note-embedded";

#[derive(Clone, serde::Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
    let logging_config = logging::LoggingConfig::default();
    logging::init_logging(&logging_config);
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        // Rust uses the dialog's picked-path scope and Android's content URI bridge.
        // The webview has no `fs:` capability.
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
    #[cfg(target_os = "android")]
    {
        builder = builder
            .plugin(tauri_plugin_syllepsis_android::init_google_drive_auth())
            .plugin(tauri_plugin_syllepsis_android::init_secure_vault())
            .plugin(tauri_plugin_syllepsis_android::init_device_conditions())
            .plugin(tauri_plugin_syllepsis_android::init_picked_file());
    }
    builder
        .manage(AppState::default())
        .manage(commands::text_import::ImportDuplicateCheckScope::default())
        .setup(move |app| {
            // Log files need the app log dir, which only exists once the app is built.
            match app.path().app_log_dir() {
                Ok(log_directory) => {
                    if let Err(error) =
                        logging::attach_log_directory(&logging_config, &log_directory)
                    {
                        tracing::error!(%error, "log files disabled");
                    }
                }
                Err(error) => tracing::error!(%error, "log files disabled: no app log directory"),
            }
            // Before anything that might read secrets (managed auto-sync below).
            #[cfg(target_os = "android")]
            android_secure_vault_backend::install_and_warm_android_secure_vault(app.handle());
            #[cfg(target_os = "android")]
            android_memory_trim::install_memory_trim_handle(app.handle());
            #[cfg(target_os = "android")]
            android_device_conditions::install_android_device_conditions(app.handle());
            // Before managed auto-sync below resolves Google Drive credentials.
            #[cfg(target_os = "android")]
            commands::sync::install_native_google_drive_authorization(app.handle());
            commands::text_import::install_picked_file_allowlist(app.handle());
            commands::picked_file_localizer::clear_stale_picked_file_copies(app.handle());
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
                app.state::<AppState>()
                    .note_open_history
                    .configure_directory(app_data_dir.join("note-open-history"));
            }
            install_note_embedded_listener(app.handle());
            commands::sync::start_managed_cloud_auto_sync(app.handle().clone());
            commands::pinlock::start_pin_session_relock_poll(app.handle().clone());
            #[cfg(all(target_os = "android", target_arch = "aarch64"))]
            model_provisioning_runner::start_embedding_model_provisioning(app.handle());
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
            get_build_info,
            // diagnostics
            export_logs,
            open_book,
            create_book_in_parent,
            platform_books_folder,
            list_tracked_books,
            forget_tracked_book,
            get_book_cover,
            set_book_cover,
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
            sidebar_summary,
            get_note,
            render_note_markdown,
            note_neighbors,
            list_notes,
            list_note_titles,
            book_order,
            task_list,
            completion_log,
            find_unfinished_follow_up,
            finish_task_with_follow_up,
            undo_task_reopening,
            commands::checklist_ticking::note_checklist,
            commands::checklist_ticking::set_checklist_item_checked,
            commands::import_review::import_batches,
            note_load_issues,
            create_note,
            update_note,
            fork_note,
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
            note_embedding_details,
            prepare_merge,
            commit_merge,
            resolve_note_link,
            // Full path, so the glob `use` list above is not reflowed (keeps parallel merges clean).
            commands::note_links::note_backlinks,
            commands::note_structure::split_note,
            commands::note_structure::extract_note_range,
            commands::note_structure::note_heading_split_points,
            add_note_category,
            bulk_add_note_category,
            placement_suggestions,
            place_note,
            preview_note_placement,
            placement_targets,
            remove_note_from_book,
            preview_note_removal,
            notebox_badges,
            notebox_orphans,
            notebox_often_opened,
            record_note_open,
            set_note_workflow_status,
            list_commentary,
            create_commentary,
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
            prepare_search,
            related_notes,
            embedding_diagnostics,
            overlap_candidates,
            duplicate_review_queue,
            dismiss_duplicate_pair,
            compare_note_wording,
            compare_text_wording,
            link_duplicate_pair,
            commands::open_questions::list_open_questions,
            commands::open_questions::create_open_question,
            commands::open_questions::update_open_question_text,
            commands::open_questions::resolve_open_question,
            commands::open_questions::reopen_open_question,
            commands::open_questions::delete_open_question,
            local_ai_status,
            remove_local_embedding_model,
            embedding_memory_probe,
            enqueue_all_stale_embeddings,
            note_editing_finished,
            graph_analysis,
            search_across_books,
            // llm
            llm_route_statuses,
            llm_default_prompts,
            cloud_llm_provider_descriptors,
            save_cloud_llm_provider_settings,
            clear_cloud_llm_provider_settings,
            test_cloud_llm_provider_connection,
            list_cloud_llm_provider_models,
            enqueue_llm_job,
            list_llm_jobs,
            list_all_llm_jobs,
            dismiss_llm_job_result,
            cancel_llm_job,
            builtin_model_manifests,
            local_model_availability,
            download_builtin_model,
            // sync (Phase 4)
            sync_to_folder,
            forget_sync_state,
            pending_mass_deletion_refusals,
            git_status,
            git_pull,
            operational_activity_summary,
            note_sync_activity,
            cloud_sync_provider_descriptors,
            cloud_sync_provider_statuses,
            connect_cloud_sync_provider,
            disconnect_cloud_sync_provider,
            activate_cloud_sync_provider,
            list_cloud_books,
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
            // privacy & lifecycle (Phase 6)
            policy_overview,
            set_note_hidden,
            set_note_exclude_from_search,
            set_note_exclude_from_publish,
            set_note_archived,
            set_note_reference_only,
            set_note_lock,
            cancel_note_unlock_request,
            note_unlock_effective_at,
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
            set_note_pin_locked,
            // knowledge packs (Phase 6)
            export_pack,
            preview_pack_export,
            read_pack_manifest,
            preview_pack,
            import_pack,
            import_pack_as_book,
            // text import
            read_text_import_file,
            save_import_recovery_copy,
            read_import_recovery_copy,
            delete_import_recovery_copy,
            preview_text_import,
            commit_text_import,
            suggest_text_import_categories,
            check_text_import_duplicates,
            cancel_text_import_duplicate_checks,
            chunk_text_import_for_llm,
            enqueue_import_llm_chunk,
            get_import_llm_job,
            clear_import_llm_jobs,
            cancel_import_llm_job,
            // merge preview AI unify drafts
            enqueue_merge_unify_job,
            get_merge_unify_job,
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
            search_api_overview,
            search_api_sample_search,
            // style cards
            list_style_cards,
            save_style_card,
            delete_style_card,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Syllepsis");
}
