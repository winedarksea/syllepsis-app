//! Device-local controls and observability for the serial model worker.

use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

use syllepsis_core::app::search as search_app;
use syllepsis_core::onnx::{self, ModelCache};
use syllepsis_core::storage::NoteStore;

use crate::book_lock::{lock_book, run_on_worker};
use crate::local_ai::{LocalAiDevicePolicy, LocalAiWorkerStatus};
use crate::state::{models_root_from_app_data, AppState};

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LocalAiStatus {
    pub worker: LocalAiWorkerStatus,
    pub embedding_coverage: syllepsis_core::embeddings::EmbeddingCoverage,
    pub embedding_model_id: String,
    pub embedding_model_cached: bool,
    /// Build and device fit of every built-in model, so the status view can explain why the
    /// embedding model cannot be downloaded instead of offering a download that would fail.
    pub model_availability: onnx::LocalModelAvailability,
    /// A phone's background download of the embedder; `not_applicable` on desktop.
    pub model_provisioning: crate::model_provisioning::ModelProvisioningStatus,
}

#[tauri::command]
pub async fn local_ai_status(app_handle: AppHandle) -> Result<LocalAiStatus, String> {
    run_on_worker(app_handle, local_ai_status_now).await
}

fn local_ai_status_now(app: &AppHandle, state: &AppState) -> Result<LocalAiStatus, String> {
    let device_capability = state.local_ai.runtime_profile().capability();
    let (mut coverage, embedding_model_id) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        (
            search_app::embedding_coverage_on_device(book, &device_capability)
                .map_err(|error| error.to_string())?,
            book.config.embedding.model_id.clone(),
        )
    };
    let embedding_manifest = onnx::builtin(&embedding_model_id)
        .ok_or_else(|| format!("unknown embedding model {embedding_model_id}"))?;
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("resolve app data dir: {error}"))?;
    // A text-only device never fetches the vision encoder, so its model is complete without it.
    let device_manifest = if device_capability.embed_images {
        embedding_manifest
    } else {
        embedding_manifest.without_vision_encoder_files()
    };
    let embedding_model_cached =
        ModelCache::new(models_root_from_app_data(&app_data_dir)).is_cached(&device_manifest);
    let worker = state.local_ai.status();
    let needs_embeddings =
        coverage.stale_notes + coverage.missing_notes + coverage.incompatible_notes;
    coverage.blocked_notes = worker.blocked_note_jobs.min(needs_embeddings);
    // A gate that holds every note job (no charger, app hidden, policy off, low memory) blocks
    // every note needing work, queued or not.
    if worker.note_block_reason.is_some() && worker.blocked_note_jobs == worker.pending_note_jobs {
        coverage.blocked_notes = needs_embeddings;
    }
    Ok(LocalAiStatus {
        worker,
        embedding_coverage: coverage,
        embedding_model_id,
        embedding_model_cached,
        model_availability: onnx::local_model_availability(onnx::total_physical_memory_mb()),
        model_provisioning: state.model_provisioner.status(),
    })
}

#[tauri::command]
pub fn get_local_ai_device_policy(state: State<AppState>) -> LocalAiDevicePolicy {
    state.local_ai.policy()
}

#[tauri::command]
pub fn update_local_ai_device_policy(
    state: State<AppState>,
    policy: LocalAiDevicePolicy,
) -> Result<LocalAiDevicePolicy, String> {
    let updated = state.local_ai.update_policy(policy)?;
    // Automatic download may have been switched on or off.
    state.model_provisioner.wake_up();
    Ok(updated)
}

/// Settings' "Remove model": frees the disk and keeps the model from downloading again until
/// the user asks for it. Async: it waits for a running download to pause.
#[cfg(any(not(target_os = "android"), target_arch = "aarch64"))]
#[tauri::command]
pub async fn remove_local_embedding_model(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::model_provisioning_runner::remove_embedding_model(&app.state::<AppState>())
    })
    .await
    .map_err(|error| format!("model removal worker failed: {error}"))?
}

#[cfg(all(target_os = "android", not(target_arch = "aarch64")))]
#[tauri::command]
pub fn remove_local_embedding_model(_state: State<AppState>) -> Result<(), String> {
    Err("local embeddings need a 64-bit ARM phone".to_string())
}

#[tauri::command]
pub fn enqueue_all_stale_embeddings(state: State<AppState>) -> Result<usize, String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    state.local_ai.enqueue_all_stale(book, true)
}

/// Async on a worker: it reads the note under the book lock, and as a sync command it ran on the
/// main thread on every note switch, where on Android it held the WebView's JS thread while it
/// waited for the lock behind a whole-book scan.
#[tauri::command]
pub async fn note_editing_finished(app: AppHandle, note_id: String) -> Result<(), String> {
    run_on_worker(app, move |app, state| {
        note_editing_finished_on_worker(app, state, note_id)
    })
    .await
}

fn note_editing_finished_on_worker(
    app: &AppHandle,
    state: &AppState,
    note_id: String,
) -> Result<(), String> {
    {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        let id = syllepsis_core::id::NoteId::parse(&note_id).map_err(|error| error.to_string())?;
        let note = book
            .store
            .read_note(&id)
            .map_err(|error| error.to_string())?;
        if state.local_ai.note_has_embedding_work(book, &note)? {
            state.local_ai.enqueue_note(book, note_id, true)?;
        }
    }

    // Finishing a note is a natural sync trigger, but rapid note exploration should not hammer
    // the cloud. Increment the generation counter so only the *last* editing-finished within the
    // debounce window actually syncs; earlier ones wake up, find a newer generation, and exit.
    let gen = state
        .sync_debounce_gen
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1);
    let debounce_gen = Arc::clone(&state.sync_debounce_gen);
    let sync_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if debounce_gen.load(Ordering::Relaxed) != gen {
            return;
        }
        let state = sync_app.state::<AppState>();
        if let Err(error) =
            crate::commands::sync::sync_connected_managed_cloud_providers(&sync_app, &state)
        {
            tracing::debug!(error = %error, "note-editing-finished sync skipped");
        }
    });
    Ok(())
}
