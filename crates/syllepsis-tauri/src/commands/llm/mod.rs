//! Commands for the optional LLM features: status, routing, proposal generation, queued jobs,
//! and built-in model downloads. LLM results are applied only as commentary proposals
//! (`commands::commentary::apply_commentary`), never by a command here.

mod proposal_fact_check_job;
mod queued_jobs;
#[cfg(test)]
mod tests_job_book_and_cancel;
#[cfg(test)]
mod tests_pin_locked_jobs;

pub use queued_jobs::*;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use syllepsis_core::app::llm::{self as app, LlmRouteStatus};
use syllepsis_core::config::ModelRef;
use syllepsis_core::llm::prompts::default_system_prompt;
use syllepsis_core::llm::{LlmTask, LOCAL_PROVIDER};
use syllepsis_core::onnx::{
    self, FileIntegrity, LocalModelAvailability, ModelCache, ModelManifest,
};
use syllepsis_core::storage::Book;

use crate::book_lock::{lock_book, with_book};
use crate::commands::cloud_llm::cloud_provider_is_configured;
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ModelDownloadFileReport {
    pub file_name: String,
    pub integrity: FileIntegrity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ModelDownloadReport {
    pub model_id: String,
    pub downloaded_files: Vec<ModelDownloadFileReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EffectiveLlmExecution {
    Local { model_ref: ModelRef },
    Cloud { model_ref: ModelRef },
}

/// Built-in system prompt for every LLM task, so Settings can show it beside a book override
/// and restore it. Needs no open book: the defaults are compiled in.
#[tauri::command]
pub fn llm_default_prompts() -> BTreeMap<LlmTask, String> {
    LlmTask::ALL
        .into_iter()
        .map(|task| (task, default_system_prompt(task).to_string()))
        .collect()
}

/// Effective provider/model route for every LLM task.
#[tauri::command]
pub fn llm_route_statuses(state: State<AppState>) -> Result<Vec<LlmRouteStatus>, String> {
    with_book!(state, book, {
        app::llm_route_statuses(book)
            .into_iter()
            .map(|mut route| {
                if route.execution_mode == app::LlmExecutionMode::Cloud {
                    route.available = cloud_provider_is_configured(&state, &route.provider)?;
                }
                Ok(route)
            })
            .collect()
    })
}

/// A queued job binds to the book it was queued in. When another book (or a copy with the same
/// note ids) is open by the time it runs or finishes, its note must not be read from or written to
/// that book, so the job fails with this error instead.
pub(crate) fn require_job_book<'a>(
    open_book: Option<&'a Book>,
    job_book_root: &Path,
) -> Result<&'a Book, String> {
    let book = open_book.ok_or_else(|| {
        format!(
            "the book changed while this job ran: {} is no longer open, so the result was not stored",
            job_book_root.display()
        )
    })?;
    if book.root != job_book_root {
        return Err(format!(
            "the book changed while this job ran: it was queued in {} but {} is open now, so the result was not stored",
            job_book_root.display(),
            book.root.display()
        ));
    }
    Ok(book)
}

/// What the generation lane needs for one job of the book at `job_book_root`, read under the book
/// lock and released immediately: the book root, the models root, the job timeout, and the book id
/// (the PIN session is checked against it when the lane picks the job up).
pub(crate) fn local_ai_paths_for_job_book(
    state: &AppState,
    job_book_root: &Path,
) -> Result<(PathBuf, PathBuf, Duration, String), String> {
    let guard = lock_book(&state.book);
    let book = require_job_book(guard.as_ref(), job_book_root)?;
    let models_root = book
        .models_root()
        .ok_or_else(|| "local model directory unavailable".to_string())?
        .to_path_buf();
    Ok((
        book.root.clone(),
        models_root,
        Duration::from_secs(book.config.llm.local_job_timeout_seconds),
        book.metadata.book_id.clone(),
    ))
}

pub(crate) fn effective_llm_execution(
    state: &AppState,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> Result<EffectiveLlmExecution, String> {
    let model_ref = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        if !book.config.llm.enabled {
            return Err(format!(
                "No runnable LLM is configured for {}.",
                task.as_str()
            ));
        }
        model_override.unwrap_or_else(|| task.model_ref(&book.config.llm.routing).clone())
    };

    if model_ref.provider == LOCAL_PROVIDER {
        ensure_local_model_available(state, task, &model_ref)?;
        return Ok(EffectiveLlmExecution::Local { model_ref });
    }
    if model_ref.provider == "offline" {
        return Err(format!(
            "No runnable LLM is configured for {} via {}/{}.",
            task.as_str(),
            model_ref.provider,
            model_ref.model
        ));
    }
    if !cloud_provider_is_configured(state, &model_ref.provider)? {
        return Err(format!(
            "No runnable LLM is configured for {} via {}/{}.",
            task.as_str(),
            model_ref.provider,
            model_ref.model
        ));
    }
    Ok(EffectiveLlmExecution::Cloud { model_ref })
}

fn ensure_local_model_available(
    state: &AppState,
    task: LlmTask,
    model_ref: &ModelRef,
) -> Result<(), String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    let Some(models_root) = book.models_root() else {
        return Err("local model directory unavailable".to_string());
    };
    let Some(model_manifest) = onnx::manifest::builtin(&model_ref.model) else {
        return Err(format!(
            "No runnable LLM is configured for {} via {}/{}.",
            task.as_str(),
            model_ref.provider,
            model_ref.model
        ));
    };
    // Name the real reason on a small device instead of the generic "no runnable LLM".
    onnx::check_model_fits_device_memory(&model_manifest, onnx::total_physical_memory_mb())
        .map_err(|error| error.to_string())?;
    if !ModelCache::new(models_root).is_cached(&model_manifest) {
        return Err(format!(
            "No runnable LLM is configured for {} via {}/{}.",
            task.as_str(),
            model_ref.provider,
            model_ref.model
        ));
    }
    Ok(())
}

/// Built-in downloadable model manifests known by this app build.
#[tauri::command]
pub fn builtin_model_manifests() -> Vec<ModelManifest> {
    onnx::builtin_manifests()
}

/// Whether this build and device can run each built-in model, so Settings and Local AI status can
/// say "not included in this build" or "not available on this device" and disable downloads.
#[tauri::command]
pub fn local_model_availability() -> LocalModelAvailability {
    onnx::local_model_availability(onnx::total_physical_memory_mb())
}

/// The manifest to download for `model_id`, refused when the device's RAM is below its
/// `min_ram_mb`: a multi-GB download the device can never load only wastes bandwidth and disk.
/// Device RAM is a parameter so tests can pose as a small device.
pub(crate) fn builtin_manifest_fitting_device(
    model_id: &str,
    device_total_mb: Option<u64>,
) -> Result<ModelManifest, String> {
    let manifest =
        onnx::builtin(model_id).ok_or_else(|| format!("unknown model id: {model_id}"))?;
    onnx::check_model_fits_device_memory(&manifest, device_total_mb)
        .map_err(|error| error.to_string())?;
    Ok(manifest)
}

/// Download any missing files for a built-in model into the machine-local app-data cache.
/// Async + `spawn_blocking`: a multi-GB download must not block the main (UI) thread.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn download_builtin_model(
    app: AppHandle,
    model_id: String,
) -> Result<ModelDownloadReport, String> {
    tauri::async_runtime::spawn_blocking(move || download_builtin_model_blocking(&app, model_id))
        .await
        .map_err(|error| format!("model download task failed: {error}"))?
}

#[cfg(not(target_os = "android"))]
fn download_builtin_model_blocking(
    app: &AppHandle,
    model_id: String,
) -> Result<ModelDownloadReport, String> {
    use crate::state::{models_root_from_app_data, CacheScope};
    use tauri::Manager;
    let state = app.state::<AppState>();
    // Before any I/O, including resolving the cache directory.
    let manifest = builtin_manifest_fitting_device(&model_id, onnx::total_physical_memory_mb())?;
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    let cache = ModelCache::new(models_root_from_app_data(&app_data_dir));
    let fetcher = onnx::HttpModelFetcher::new().map_err(|e| e.to_string())?;
    let downloaded = onnx::download_missing(&cache, &manifest, &fetcher)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(file_name, integrity)| ModelDownloadFileReport {
            file_name,
            integrity,
        })
        .collect();
    state.invalidate_llm_service();
    state.invalidate_derived_caches(CacheScope::All);
    if manifest.kind == onnx::ModelKind::Embedding {
        if let Some(book) = lock_book(&state.book).as_ref() {
            let _ = state.local_ai.enqueue_all_stale(book, true);
        }
    }
    Ok(ModelDownloadReport {
        model_id,
        downloaded_files: downloaded,
    })
}

/// On a phone only the embedder downloads, and in the background: the provisioner fetches it
/// over unmetered network (a press here skips the charger wait) and reports progress in the
/// Local AI status. The LLM stays desktop-only. The RAM gate runs first either way.
#[cfg(target_os = "android")]
#[tauri::command]
pub fn download_builtin_model(
    _app: AppHandle,
    state: State<AppState>,
    model_id: String,
) -> Result<ModelDownloadReport, String> {
    builtin_manifest_fitting_device(&model_id, onnx::total_physical_memory_mb())?;
    if model_id != onnx::EMBEDDINGGEMMA_ID {
        return Err(format!(
            "local model {model_id} cannot be downloaded on Android: only the embedding model runs on phones"
        ));
    }
    request_phone_embedding_model_download(&state)?;
    Ok(ModelDownloadReport {
        model_id,
        downloaded_files: Vec::new(),
    })
}

#[cfg(all(target_os = "android", target_arch = "aarch64"))]
fn request_phone_embedding_model_download(state: &AppState) -> Result<(), String> {
    crate::model_provisioning_runner::request_embedding_model_download(state)
}

/// 32-bit and x86 Android builds carry no ONNX runtime (Cargo.toml target split).
#[cfg(all(target_os = "android", not(target_arch = "aarch64")))]
fn request_phone_embedding_model_download(_state: &AppState) -> Result<(), String> {
    Err("local embeddings need a 64-bit ARM phone".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_prompts_cover_every_task_keyed_by_serde_name() {
        let prompts = llm_default_prompts();
        assert_eq!(prompts.len(), LlmTask::ALL.len());
        assert!(prompts.values().all(|prompt| !prompt.trim().is_empty()));
        let json = serde_json::to_value(&prompts).unwrap();
        assert!(json["import_split"]
            .as_str()
            .unwrap()
            .contains("JSON array"));
    }

    #[test]
    fn download_report_serializes_integrity_as_a_typed_enum() {
        let report = ModelDownloadFileReport {
            file_name: "model.onnx".to_string(),
            integrity: FileIntegrity::Verified,
        };

        let json = serde_json::to_value(report).unwrap();

        assert_eq!(json["integrity"], "verified");

        let mismatch_report = ModelDownloadFileReport {
            file_name: "model.onnx".to_string(),
            integrity: FileIntegrity::Mismatch {
                expected: "expected".to_string(),
                actual: "actual".to_string(),
            },
        };
        let mismatch_json = serde_json::to_value(mismatch_report).unwrap();
        assert_eq!(
            mismatch_json["integrity"]["mismatch"]["expected"],
            "expected"
        );
        assert_eq!(mismatch_json["integrity"]["mismatch"]["actual"], "actual");
    }

    #[test]
    fn download_is_refused_on_a_device_below_the_model_ram_floor() {
        let llm = onnx::builtin(onnx::BUNDLED_LLM_ID).unwrap();
        let small_device_mb = u64::from(llm.min_ram_mb) - 1;

        let refusal = builtin_manifest_fitting_device(onnx::BUNDLED_LLM_ID, Some(small_device_mb))
            .expect_err("a device below min_ram_mb must not download the model");

        assert!(refusal.contains("RAM"), "unexpected refusal: {refusal}");
        assert!(refusal.contains(onnx::BUNDLED_LLM_ID));
    }

    #[test]
    fn download_proceeds_on_a_device_at_the_ram_floor_or_with_unknown_ram() {
        let llm = onnx::builtin(onnx::BUNDLED_LLM_ID).unwrap();
        let at_floor = Some(u64::from(llm.min_ram_mb));

        assert_eq!(
            builtin_manifest_fitting_device(onnx::BUNDLED_LLM_ID, at_floor)
                .unwrap()
                .id,
            onnx::BUNDLED_LLM_ID
        );
        assert!(builtin_manifest_fitting_device(onnx::BUNDLED_LLM_ID, None).is_ok());
    }
}
