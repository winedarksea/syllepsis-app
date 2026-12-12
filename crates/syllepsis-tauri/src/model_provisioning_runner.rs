//! The background thread that carries out [`provisioning_step`] on a phone: waits for the right
//! conditions, downloads with pausing, then resumes the embedding queue. Also the "Remove model"
//! and "Download now" entry points the Settings view calls.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use syllepsis_core::onnx::{
    builtin, download_missing, is_paused_download_error, DownloadControl, HttpModelFetcher,
    ModelCache, ModelManifest, EMBEDDINGGEMMA_ID,
};
use syllepsis_core::storage::layout;
use tauri::{AppHandle, Manager};

use crate::book_lock::lock_book;
use crate::model_provisioning::{
    free_storage_mb, missing_model_mb, provisioning_step, EmbeddingModelProvisioner,
    ModelProvisioningStatus, ProvisioningInputs, ProvisioningStep,
};
use crate::retired_model_caches::remove_every_retired_model_cache;
use crate::state::{models_root_from_app_data, AppState, CacheScope};

/// How long an installed or turned-off provisioner sleeps before re-checking; any change it must
/// react to (removal, a Download press) wakes it sooner.
const SETTLED_RECHECK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Start the provisioning thread. Phones only: desktop installs from the app bundle.
pub fn start_embedding_model_provisioning(app: &AppHandle) {
    let app_data_dir = match app.path().app_data_dir() {
        Ok(directory) => directory,
        Err(error) => {
            tracing::error!(%error, "model provisioning disabled: no app data directory");
            return;
        }
    };
    let models_root = models_root_from_app_data(&app_data_dir);
    let provisioner = Arc::clone(&app.state::<AppState>().model_provisioner);
    provisioner.set_models_root(models_root.clone());
    let thread_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("syllepsis-model-provisioner".into())
        .spawn(move || {
            // Off the launch path: removing an old model's weights is a large delete.
            remove_every_retired_model_cache(&models_root);
            provisioning_loop(&thread_app, &provisioner, &models_root)
        });
    if let Err(error) = spawned {
        tracing::error!(%error, "model provisioning thread failed to start");
    }
}

/// The manifest this device fetches: without the vision encoder on a text-only profile.
fn device_manifest(state: &AppState) -> Option<ModelManifest> {
    let full = builtin(EMBEDDINGGEMMA_ID)?;
    Some(if state.local_ai.runtime_profile().embeds_images {
        full
    } else {
        full.without_vision_encoder_files()
    })
}

fn provisioning_loop(app: &AppHandle, provisioner: &EmbeddingModelProvisioner, models_root: &Path) {
    loop {
        let state = app.state::<AppState>();
        let Some(manifest) = device_manifest(&state) else {
            return;
        };
        if let Err(error) = std::fs::create_dir_all(models_root) {
            provisioner.set_status(ModelProvisioningStatus::Failed {
                message: format!("create model directory: {error}"),
            });
            provisioner.sleep(EmbeddingModelProvisioner::failed_download_retry_interval());
            continue;
        }
        let cache = ModelCache::new(models_root);
        let user_requested = provisioner.user_requested();
        // Cached conditions: this thread never runs on the Android main thread or under a lock.
        let conditions = state.local_ai.device_conditions();
        let step = provisioning_step(&ProvisioningInputs {
            tier: state.local_ai.runtime_profile().tier,
            model_cached: cache.is_cached(&manifest),
            auto_download_enabled: state.local_ai.policy().auto_download_embedding_model,
            user_requested,
            conditions: &conditions,
            free_storage_mb: free_storage_mb(models_root),
            missing_model_mb: missing_model_mb(&cache, &manifest),
        });
        match step {
            ProvisioningStep::Done(status) => {
                provisioner.set_status(status);
                provisioner.sleep(SETTLED_RECHECK_INTERVAL);
            }
            ProvisioningStep::Wait(reason) => {
                provisioner.set_status(ModelProvisioningStatus::Waiting { reason });
                provisioner.sleep(EmbeddingModelProvisioner::waiting_recheck_interval());
            }
            ProvisioningStep::Download => {
                let download_guard = provisioner.download_guard();
                let outcome =
                    download_with_pausing(app, provisioner, &cache, &manifest, user_requested);
                drop(download_guard);
                match outcome {
                    // The next pass reports Installed.
                    Ok(()) => {
                        tracing::info!("embedding model downloaded");
                        provisioner.clear_user_request();
                        resume_embedding_queue(app);
                    }
                    // The next pass reports what it is waiting for.
                    Err(DownloadFailure::Paused) => {
                        tracing::info!("embedding model download paused");
                    }
                    Err(DownloadFailure::Failed(message)) => {
                        tracing::error!(error = %message, "embedding model download failed");
                        provisioner.set_status(ModelProvisioningStatus::Failed { message });
                        provisioner
                            .sleep(EmbeddingModelProvisioner::failed_download_retry_interval());
                    }
                }
            }
        }
    }
}

fn download_with_pausing(
    app: &AppHandle,
    provisioner: &EmbeddingModelProvisioner,
    cache: &ModelCache,
    manifest: &ModelManifest,
    user_requested: bool,
) -> Result<(), DownloadFailure> {
    let conditions_app = app.clone();
    let progress_app = app.clone();
    let fetcher = HttpModelFetcher::with_control(DownloadControl {
        keep_going: Box::new(move || {
            let state = conditions_app.state::<AppState>();
            // Removal turns automatic download off and clears the request: stop at once.
            let still_wanted = state.model_provisioner.user_requested()
                || state.local_ai.policy().auto_download_embedding_model;
            let conditions = state.local_ai.device_conditions();
            still_wanted
                && conditions.unmetered_network == Some(true)
                && (user_requested || conditions.is_charging(true))
        }),
        on_progress: Box::new(move |item, bytes_done| {
            let file_name = item
                .dest
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            progress_app
                .state::<AppState>()
                .model_provisioner
                .set_status(ModelProvisioningStatus::Downloading {
                    file_name,
                    bytes_done,
                    bytes_total: item.size_bytes.unwrap_or(bytes_done),
                });
        }),
    })
    .map_err(|error| DownloadFailure::Failed(error.to_string()))?;
    provisioner.set_status(ModelProvisioningStatus::Downloading {
        file_name: String::new(),
        bytes_done: 0,
        bytes_total: 0,
    });
    download_missing(cache, manifest, &fetcher)
        .map(|_| ())
        .map_err(|error| {
            if is_paused_download_error(&error) {
                DownloadFailure::Paused
            } else {
                DownloadFailure::Failed(error.to_string())
            }
        })
}

enum DownloadFailure {
    /// Conditions stopped holding; the `.part` bytes are kept for a ranged resume.
    Paused,
    Failed(String),
}

/// A newly available embedder: drop caches built without it and queue the stale notes.
pub fn resume_embedding_queue(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.invalidate_derived_caches(CacheScope::All);
    let guard = lock_book(&state.book);
    if let Some(book) = guard.as_ref() {
        let _ = state.local_ai.enqueue_all_stale(book, true);
    }
}

/// "Download model" on a phone: turn automatic download back on and try now, without waiting
/// for a charger. Progress shows in the Local AI status.
pub fn request_embedding_model_download(state: &AppState) -> Result<(), String> {
    let mut policy = state.local_ai.policy();
    policy.auto_download_embedding_model = true;
    state.local_ai.update_policy(policy)?;
    state.model_provisioner.request_download_now();
    Ok(())
}

/// "Remove model": turn automatic download off (so it does not come straight back), drop the
/// loaded model and delete its files. A running download pauses within one chunk and is waited
/// for, so it never writes on into a deleted folder. A running embedding job finishes on its open
/// session; unix keeps deleted files readable until they are closed. Blocks: never call it on
/// the Android main thread, which the download's conditions read may be waiting for.
pub fn remove_embedding_model(state: &AppState) -> Result<(), String> {
    let models_root = state
        .model_provisioner
        .models_root()
        .ok_or_else(|| "the model directory is unknown".to_string())?;
    let mut policy = state.local_ai.policy();
    policy.auto_download_embedding_model = false;
    state.local_ai.update_policy(policy)?;
    state.model_provisioner.clear_user_request();
    state.local_ai.request_model_unload();
    let _download_paused = state.model_provisioner.download_guard();
    remove_model_directory(&models_root, EMBEDDINGGEMMA_ID)?;
    state.invalidate_derived_caches(CacheScope::All);
    state.model_provisioner.wake_up();
    Ok(())
}

/// Delete `{models_root}/{model_id}` only when it is a real directory that holds no book: the
/// models root can be overridden, and a symlink's target could be anywhere.
fn remove_model_directory(models_root: &Path, model_id: &str) -> Result<(), String> {
    let directory: PathBuf = models_root.join(model_id);
    match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.is_dir() && !directory.join(layout::CONFIG_FILE).exists() => {
            std::fs::remove_dir_all(&directory)
                .map_err(|error| format!("remove {}: {error}", directory.display()))
        }
        Ok(_) => Err(format!(
            "{} is not a model directory; left alone",
            directory.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("inspect {}: {error}", directory.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removal_deletes_only_a_real_model_directory() {
        let models = tempfile::tempdir().unwrap();
        let model = models.path().join(EMBEDDINGGEMMA_ID);
        std::fs::create_dir_all(model.join("onnx")).unwrap();
        std::fs::write(model.join("onnx/model.onnx"), b"weights").unwrap();
        remove_model_directory(models.path(), EMBEDDINGGEMMA_ID).unwrap();
        assert!(!model.exists());
        // Nothing there is fine.
        remove_model_directory(models.path(), EMBEDDINGGEMMA_ID).unwrap();

        std::fs::create_dir_all(&model).unwrap();
        std::fs::write(model.join(layout::CONFIG_FILE), b"title: notes\n").unwrap();
        assert!(remove_model_directory(models.path(), EMBEDDINGGEMMA_ID).is_err());
        assert!(
            model.join(layout::CONFIG_FILE).exists(),
            "a book is never deleted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn removal_never_follows_a_symlink() {
        let models = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("keep.txt"), b"keep").unwrap();
        std::os::unix::fs::symlink(outside.path(), models.path().join(EMBEDDINGGEMMA_ID)).unwrap();
        assert!(remove_model_directory(models.path(), EMBEDDINGGEMMA_ID).is_err());
        assert!(outside.path().join("keep.txt").exists());
    }
}
