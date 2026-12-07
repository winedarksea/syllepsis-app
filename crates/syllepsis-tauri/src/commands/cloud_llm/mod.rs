//! Device-local cloud LLM credential commands.
//!
//! API keys must never be written to book config or markdown. The desktop shell stores them in
//! the OS keychain and exposes only boolean status to the UI. Provider execution also happens in
//! the shell so secrets do not cross the IPC boundary.
//!
//! Layout: `credentials` (vault + caches), `endpoint_policy` (which hosts may receive the key),
//! `connection` (model-list / connection test), `generation` (completion requests and parsing).
//! Every command that does network I/O is async and runs the blocking HTTP client on a blocking
//! thread, so an unreachable server cannot freeze the UI.

mod config;
mod connection;
mod credentials;
mod endpoint_policy;
mod generation;

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use syllepsis_core::app::commands::MergeNotesRequest;
use syllepsis_core::app::llm::{self as app, CloudLlmCompletion, CloudLlmPrompt};
use syllepsis_core::config::ModelRef;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal};

use crate::book_lock::lock_book;
use crate::commands::llm::require_job_book;
use crate::commands::pinlock::session_key_for_book;
use crate::secrets::{KeyringVaultStore, VaultStore};
use crate::state::AppState;

use credentials::CloudLlmStateHandles;
use generation::CloudLlmGeneration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudLlmProviderDescriptor {
    pub provider: String,
    pub display_name: String,
    pub base_url_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudLlmProviderSettings {
    pub provider: String,
    /// `None` leaves the existing key unchanged; an empty string clears it.
    pub api_key: Option<String>,
    /// `None` leaves the existing base URL unchanged; an empty string clears it.
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudLlmModel {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudLlmConnectionTestResult {
    pub provider: String,
    pub display_name: String,
    pub model_count: usize,
    pub models: Vec<CloudLlmModel>,
    pub authentication_status: CloudLlmAuthenticationStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum CloudLlmAuthenticationStatus {
    Verified,
    NotRequired,
    NotTested,
    Inconclusive,
}

/// Built-in cloud provider descriptors known to the management UI.
#[tauri::command]
pub fn cloud_llm_provider_descriptors() -> Vec<CloudLlmProviderDescriptor> {
    provider_descriptors()
}

/// Save or clear provider credentials in the OS keychain. This is the only path that updates the
/// cached credentials.
#[tauri::command]
pub fn save_cloud_llm_provider_settings(
    state: State<AppState>,
    settings: CloudLlmProviderSettings,
) -> Result<(), String> {
    let handles = CloudLlmStateHandles::from_app_state(&state);
    credentials::save_settings_and_refresh_caches(&handles, &mut KeyringVaultStore::new(), settings)
}

/// Clear all credential fields for a provider.
#[tauri::command]
pub fn clear_cloud_llm_provider_settings(
    state: State<AppState>,
    provider: String,
) -> Result<(), String> {
    let handles = CloudLlmStateHandles::from_app_state(&state);
    credentials::clear_settings_and_caches(&handles, &mut KeyringVaultStore::new(), &provider)
}

/// Validate draft or stored credentials with a model-list request that consumes no LLM tokens.
#[tauri::command]
pub async fn test_cloud_llm_provider_connection(
    state: State<'_, AppState>,
    settings: CloudLlmProviderSettings,
) -> Result<CloudLlmConnectionTestResult, String> {
    let handles = CloudLlmStateHandles::from_app_state(&state);
    run_on_blocking_thread(move || {
        test_connection_and_cache_saved_models(&handles, &mut KeyringVaultStore::new(), &settings)
    })
    .await
}

/// Return cached provider models or refresh them from stored credentials when stale.
#[tauri::command]
pub async fn list_cloud_llm_provider_models(
    state: State<'_, AppState>,
    provider: String,
) -> Result<Vec<CloudLlmModel>, String> {
    let handles = CloudLlmStateHandles::from_app_state(&state);
    run_on_blocking_thread(move || {
        descriptor_for(&provider)?;
        if let Some(models) = credentials::cached_cloud_models(&handles, &provider) {
            return Ok(models);
        }
        let models =
            connection::list_provider_models(&handles, &mut KeyringVaultStore::new(), &provider)?;
        credentials::cache_cloud_models(&handles, &provider, &models);
        Ok(models)
    })
    .await
}

/// A connection test caches its model list only when it ran on saved credentials: a list fetched
/// from a typed-but-unsaved host or key does not describe the saved configuration.
fn test_connection_and_cache_saved_models(
    handles: &CloudLlmStateHandles,
    store: &mut impl VaultStore,
    settings: &CloudLlmProviderSettings,
) -> Result<CloudLlmConnectionTestResult, String> {
    let result = connection::test_connection(handles, store, settings)?;
    if credentials::settings_have_no_draft_overrides(settings) {
        credentials::cache_cloud_models(handles, &result.provider, &result.models);
    }
    Ok(result)
}

/// Run blocking work (reqwest blocking client, keychain) off the async runtime and the main thread.
async fn run_on_blocking_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("cloud LLM worker thread failed: {e}"))?
}

pub(crate) fn cloud_provider_is_configured(
    state: &AppState,
    provider: &str,
) -> Result<bool, String> {
    credentials::provider_is_configured(
        &CloudLlmStateHandles::from_app_state(state),
        &mut KeyringVaultStore::new(),
        provider,
    )
}

/// Blocking: callers must already be off the main thread (queued-job workers). The note is read
/// from, and the proposal checked against, the book at `job_book_root`; another open book fails.
/// A PIN-locked note is sent only if the PIN session is unlocked when the prompt is built, just
/// before the send; otherwise it is refused before any request exists.
pub(crate) fn generate_cloud_proposal_for_state(
    state: &AppState,
    job_book_root: &Path,
    note_id: String,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> Result<Proposal, String> {
    let prompt = prepare_prompt_for_stored_note(
        state,
        job_book_root,
        &note_id,
        task,
        model_override,
        options,
    )?;
    // A cancel while the prompt was being built must stop the note from being sent.
    options
        .cancellation
        .check()
        .map_err(|error| error.to_string())?;
    let generation = generation::execute_cloud_prompt(
        &CloudLlmStateHandles::from_app_state(state),
        &mut KeyringVaultStore::new(),
        &prompt,
    )?;
    proposal_from_completed_prompt(state, job_book_root, prompt, generation)
}

/// Generate a cloud proposal for a transient note that is not stored in the book (import
/// chunks). The proposal is wrapped directly since there is no stored target to validate.
pub(crate) fn generate_cloud_proposal_for_inline_note(
    state: &AppState,
    note: &syllepsis_core::model::Note,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> Result<Proposal, String> {
    let prompt = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        app::prepare_cloud_prompt_for_note_with_options(book, note, task, model_override, options)
            .map_err(|e| e.to_string())?
    };
    send_prompt_for_transient_note(state, note.id.clone(), prompt, options)
}

/// Draft a merge body ([`LlmTask::Unify`]) in the cloud. The participants are read from the book
/// at `job_book_root` when the prompt is built, just before the send, each PIN-locked one only
/// with the session key looked up at that moment (WU9); the reply goes back to the caller, not to
/// commentary.
pub(crate) fn generate_cloud_unify_proposal(
    state: &AppState,
    job_book_root: &Path,
    merge: &MergeNotesRequest,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> Result<Proposal, String> {
    let (target, prompt) = {
        let guard = lock_book(&state.book);
        let book = require_job_book(guard.as_ref(), job_book_root)?;
        let pin_key = session_key_for_book(state, book);
        let unify_note = app::unify::unify_input_note(book, merge, pin_key.as_ref())
            .map_err(|e| e.to_string())?;
        let prompt = app::prepare_cloud_prompt_for_note_with_options(
            book,
            &unify_note,
            LlmTask::Unify,
            model_override,
            options,
        )
        .map_err(|e| e.to_string())?;
        (unify_note.id, prompt)
    };
    send_prompt_for_transient_note(state, target, prompt, options)
}

/// Send a prompt built from a transient note and wrap the reply. A cancel while the prompt was
/// being built stops the text from being sent.
fn send_prompt_for_transient_note(
    state: &AppState,
    target: syllepsis_core::id::NoteId,
    prompt: CloudLlmPrompt,
    options: &LlmTaskOptions,
) -> Result<Proposal, String> {
    options
        .cancellation
        .check()
        .map_err(|error| error.to_string())?;
    let generation = generation::execute_cloud_prompt(
        &CloudLlmStateHandles::from_app_state(state),
        &mut KeyringVaultStore::new(),
        &prompt,
    )?;
    let mut proposal = Proposal::new(
        target,
        prompt.task,
        ModelRef::new(prompt.provider, prompt.model),
        generation.content,
        true,
    );
    proposal.truncated = generation.truncated;
    proposal.base_body_sha256 = prompt.base_body_sha256;
    proposal.base_summary_sha256 = prompt.base_summary_sha256;
    Ok(proposal)
}

fn prepare_prompt_for_stored_note(
    state: &AppState,
    job_book_root: &Path,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> Result<CloudLlmPrompt, String> {
    let guard = lock_book(&state.book);
    let book = require_job_book(guard.as_ref(), job_book_root)?;
    let pin_key = session_key_for_book(state, book);
    app::prepare_cloud_prompt_with_options(
        book,
        note_id,
        task,
        model_override,
        options,
        pin_key.as_ref(),
    )
    .map_err(|e| e.to_string())
}

fn proposal_from_completed_prompt(
    state: &AppState,
    job_book_root: &Path,
    prompt: CloudLlmPrompt,
    generation: CloudLlmGeneration,
) -> Result<Proposal, String> {
    let guard = lock_book(&state.book);
    let book = require_job_book(guard.as_ref(), job_book_root)?;
    let pin_key = session_key_for_book(state, book);
    app::proposal_from_cloud_completion(
        book,
        completion_from_prompt(prompt, generation),
        pin_key.as_ref(),
    )
    .map_err(|e| e.to_string())
}

fn completion_from_prompt(
    prompt: CloudLlmPrompt,
    generation: CloudLlmGeneration,
) -> CloudLlmCompletion {
    CloudLlmCompletion {
        target_note_id: prompt.target_note_id,
        task: prompt.task,
        provider: prompt.provider,
        model: prompt.model,
        content: generation.content,
        truncated: generation.truncated,
        base_body_sha256: prompt.base_body_sha256,
        base_summary_sha256: prompt.base_summary_sha256,
    }
}

fn provider_descriptors() -> Vec<CloudLlmProviderDescriptor> {
    vec![
        CloudLlmProviderDescriptor {
            provider: "anthropic".to_string(),
            display_name: "Anthropic".to_string(),
            base_url_required: false,
        },
        CloudLlmProviderDescriptor {
            provider: "openai_compatible".to_string(),
            display_name: "OpenAI-compatible".to_string(),
            base_url_required: true,
        },
    ]
}

fn descriptor_for(provider: &str) -> Result<CloudLlmProviderDescriptor, String> {
    provider_descriptors()
        .into_iter()
        .find(|descriptor| descriptor.provider == provider)
        .ok_or_else(|| format!("unknown cloud LLM provider: {provider}"))
}

#[cfg(test)]
mod tests;
