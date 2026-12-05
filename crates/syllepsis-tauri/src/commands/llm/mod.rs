//! Commands for the optional LLM features: status, routing, proposal generation, queued jobs,
//! and built-in model downloads. LLM results are applied only as commentary proposals
//! (`commands::commentary::apply_commentary`), never by a command here.

mod queued_jobs;

pub use queued_jobs::*;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use syllepsis_core::app::llm::{
    self as app, CloudLlmCompletion, CloudLlmPrompt, LlmRouteStatus, LlmStatus,
};
use syllepsis_core::config::ModelRef;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal, LOCAL_PROVIDER};
use syllepsis_core::onnx::{self, FileIntegrity, ModelCache, ModelCacheStatus, ModelManifest};

use crate::book_lock::{lock_book, with_book};
use crate::commands::cloud_llm;
use crate::commands::cloud_llm::cloud_provider_is_configured;
use crate::state::{models_root_from_app_data, AppState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDownloadFileReport {
    pub file_name: String,
    pub integrity: FileIntegrity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDownloadReport {
    pub model_id: String,
    pub downloaded_files: Vec<ModelDownloadFileReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EffectiveLlmExecution {
    Local { model_ref: ModelRef },
    Cloud { model_ref: ModelRef },
}

/// Current LLM provider/config status for the management view.
#[tauri::command]
pub fn llm_status(state: State<AppState>) -> Result<LlmStatus, String> {
    with_book!(state, book, { Ok(app::llm_status(book)) })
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

/// The open book's root and models root, read under the book lock and released immediately.
fn local_ai_paths(state: &AppState) -> Result<(PathBuf, PathBuf), String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    let models_root = book
        .models_root()
        .ok_or_else(|| "local model directory unavailable".to_string())?
        .to_path_buf();
    Ok((book.root.clone(), models_root))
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

/// Generate (but do not apply) a proposal for a note and task.
#[tauri::command]
pub async fn generate_proposal(
    app: AppHandle,
    note_id: String,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> Result<Proposal, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        match effective_llm_execution(&state, task, model_override)? {
            EffectiveLlmExecution::Cloud { model_ref } => {
                cloud_llm::generate_cloud_proposal_for_state(
                    &state,
                    note_id,
                    task,
                    Some(model_ref),
                    &LlmTaskOptions::default(),
                )
            }
            EffectiveLlmExecution::Local { model_ref } => {
                // Only the paths are read under the book lock: the worker opens the book itself,
                // so holding the lock through a multi-minute inference would freeze every command.
                let (book_root, models_root) = local_ai_paths(&state)?;
                state.local_ai.submit_llm_path(
                    book_root,
                    models_root,
                    note_id,
                    task,
                    Some(model_ref),
                    LlmTaskOptions::default(),
                )
            }
        }
    })
    .await
    .map_err(|error| format!("LLM worker failed: {error}"))?
}

/// Prepare a routed prompt for shell-owned cloud/local-server execution.
#[tauri::command]
pub fn prepare_cloud_prompt(
    state: State<AppState>,
    note_id: String,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> Result<CloudLlmPrompt, String> {
    with_book!(state, book, {
        app::prepare_cloud_prompt(book, &note_id, task, model_override).map_err(|e| e.to_string())
    })
}

/// Wrap external provider output into the shared proposal/acceptance flow.
#[tauri::command]
pub fn proposal_from_cloud_completion(
    state: State<AppState>,
    completion: CloudLlmCompletion,
) -> Result<Proposal, String> {
    with_book!(state, book, {
        app::proposal_from_cloud_completion(book, completion).map_err(|e| e.to_string())
    })
}

/// Built-in downloadable model manifests known by this app build.
#[tauri::command]
pub fn builtin_model_manifests() -> Vec<ModelManifest> {
    onnx::builtin_manifests()
}

/// Inspect the machine-local cache status for every built-in model.
#[tauri::command]
pub fn builtin_model_cache_statuses(
    app: AppHandle,
    verify_hashes: bool,
) -> Result<Vec<ModelCacheStatus>, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    let cache = ModelCache::new(models_root_from_app_data(&app_data_dir));
    onnx::builtin_manifests()
        .iter()
        .map(|manifest| {
            onnx::inspect_model_cache(&cache, manifest, verify_hashes).map_err(|e| e.to_string())
        })
        .collect()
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
    let state = app.state::<AppState>();
    let manifest =
        onnx::builtin(&model_id).ok_or_else(|| format!("unknown model id: {model_id}"))?;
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
    state.invalidate_graph_corpus();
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

/// No `onnx` on Android (Cargo.toml target split) — there is no local-model runtime to download
/// for; local AI is desktop-only initially.
#[cfg(target_os = "android")]
#[tauri::command]
pub fn download_builtin_model(
    _app: AppHandle,
    _state: State<AppState>,
    model_id: String,
) -> Result<ModelDownloadReport, String> {
    Err(format!(
        "local model {model_id} cannot be downloaded on Android: local AI is desktop-only"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
