//! Application command surface for the LLM features: report status, build prompts, and generate
//! proposals for a note.
//!
//! Generation and acceptance are separate so the human stays in the loop. Every result is stored
//! as a commentary proposal ([`store_llm_result_as_commentary`]) and applied only through
//! [`crate::app::commentary::apply_commentary`], so one path carries the stale-base, lock, and
//! fact-check guards; `auto_accept` uses that same path.
//!
//! PIN-locked notes (decision 6, privacy-security.md): a stored note's body is ciphertext, so the
//! caller passes the PIN session's key (`pin_key`). With it the note is decrypted in memory for
//! the prompt and its results are stored sealed; without it the note is refused before any prompt
//! is built, so a note that is still locked is never sent to any model.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::ModelRef;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::llm::prompts;
use crate::llm::prompts::LlmTaskOptions;
use crate::llm::selection::select_llm_provider;
use crate::llm::{LlmService, LlmTask, Proposal};
use crate::model::Note;
use crate::onnx::{manifest, ModelCache};
use crate::pinlock::BookKey;
use crate::storage::{Book, NoteStore};

mod results;
pub mod unify;

pub use results::{
    store_llm_result_as_commentary, store_llm_result_as_commentary_with_pin_key, StoredLlmResult,
};

/// A snapshot of the LLM configuration for the management UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LlmStatus {
    /// Active top-level provider name (e.g. `local`).
    pub provider: String,
    /// Whether the active provider performs real inference.
    pub live: bool,
    /// Whether LLM features are enabled in config.
    pub enabled: bool,
    /// Whether proposals are auto-accepted.
    pub auto_accept: bool,
}

/// How the UI should execute a routed task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum LlmExecutionMode {
    /// LLM features are disabled at the book level.
    Disabled,
    /// Use the in-process bundled ONNX provider.
    Local,
    /// Use shell-owned cloud/local-server execution.
    Cloud,
    /// No configured model-backed route is currently runnable.
    Unavailable,
}

/// Effective route for one LLM task, including local model cache availability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LlmRouteStatus {
    pub task: LlmTask,
    pub provider: String,
    pub model: String,
    pub execution_mode: LlmExecutionMode,
    pub available: bool,
}

/// A prompt package for a shell-owned cloud/local-server provider call. Rust owns routing and
/// prompt construction so provider differences do not drift the task contracts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudLlmPrompt {
    pub target_note_id: String,
    pub task: LlmTask,
    pub provider: String,
    pub model: String,
    pub system: String,
    pub user: String,
    pub output_contract: String,
    /// SHA-256 of the body the prompt was built from; carried back on the completion so the
    /// proposal can detect edits made while the provider was running.
    #[serde(default)]
    pub base_body_sha256: Option<String>,
    /// SHA-256 of the summary the prompt was built from, carried back like the body hash.
    #[serde(default)]
    pub base_summary_sha256: Option<String>,
}

/// A cloud completion returned to Rust for wrapping into the shared proposal/acceptance flow.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CloudLlmCompletion {
    pub target_note_id: String,
    pub task: LlmTask,
    pub provider: String,
    pub model: String,
    pub content: String,
    /// The provider stopped at its output-token limit, so `content` is incomplete.
    #[serde(default)]
    pub truncated: bool,
    /// Echo of [`CloudLlmPrompt::base_body_sha256`].
    #[serde(default)]
    pub base_body_sha256: Option<String>,
    /// Echo of [`CloudLlmPrompt::base_summary_sha256`].
    #[serde(default)]
    pub base_summary_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct QueuedLlmJobRequest {
    pub target_note_id: String,
    pub task: LlmTask,
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub model_override: Option<ModelRef>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub style_card_id: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub style_overrides: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub summary_variant: crate::llm::prompts::SummaryVariant,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub rewrite_mode: crate::llm::prompts::RewriteMode,
    /// When set, the stored commentary result will have `approves_commentary_id` pointing at this
    /// proposal. Used to auto-link a fact-check to the proposal it evaluates.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub for_proposal_id: Option<String>,
}

impl QueuedLlmJobRequest {
    pub fn task_options(&self) -> LlmTaskOptions {
        LlmTaskOptions {
            style_card_id: self.style_card_id.clone(),
            style_overrides: self.style_overrides.clone(),
            summary_variant: self.summary_variant,
            rewrite_mode: self.rewrite_mode,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum QueuedLlmJobStatus {
    Queued,
    Running,
    Complete,
    Failed,
    /// Stopped by the user before a result was stored; any late result is discarded.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct QueuedLlmJobResult {
    pub job_id: String,
    pub status: QueuedLlmJobStatus,
    pub target_note_id: String,
    pub task: LlmTask,
    pub proposal: Option<Proposal>,
    #[serde(default)]
    pub commentary_id: Option<String>,
    /// `auto_accept` applied the stored proposal to the note.
    #[serde(default)]
    pub auto_applied: bool,
    pub error: Option<String>,
}

/// Build the LLM service for this book, selecting the configured ONNX local model.
fn service_for(book: &Book) -> CoreResult<LlmService> {
    let provider = select_llm_provider(book.models_root(), &book.config.llm)?;
    Ok(LlmService::new(provider, book.config.llm.routing.clone()))
}

/// Report the current LLM status.
pub fn llm_status(book: &Book) -> LlmStatus {
    LlmStatus {
        provider: if book.config.llm.enabled {
            book.config.llm.provider.clone()
        } else {
            "disabled".to_string()
        },
        live: book.config.llm.enabled
            && book.config.llm.provider == crate::llm::selection::LOCAL_PROVIDER
            && local_model_is_cached(book, &book.config.llm.local_model),
        enabled: book.config.llm.enabled,
        auto_accept: book.config.llm.auto_accept,
    }
}

/// Report the effective route for every supported task. This keeps the UI from guessing whether
/// an action should call local generation, cloud prompt handoff, or show a setup error.
pub fn llm_route_statuses(book: &Book) -> Vec<LlmRouteStatus> {
    LLM_TASKS
        .iter()
        .copied()
        .map(|task| {
            let model_ref = task.model_ref(&book.config.llm.routing).clone();
            let (execution_mode, available) = route_execution_mode(book, &model_ref);
            LlmRouteStatus {
                task,
                provider: model_ref.provider,
                model: model_ref.model,
                execution_mode,
                available,
            }
        })
        .collect()
}

/// Generate a proposal for `note_id` and `task`. Does not modify the note.
pub fn generate_proposal(book: &Book, note_id: &str, task: LlmTask) -> CoreResult<Proposal> {
    let service = service_for(book)?;
    generate_proposal_with_service(book, &service, note_id, task, None)
}

/// Prepare a routed prompt for a shell-owned cloud/local-server call. Local routes should use
/// [`generate_proposal`] so the built-in model stays centralized.
pub fn prepare_cloud_prompt(
    book: &Book,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> CoreResult<CloudLlmPrompt> {
    prepare_cloud_prompt_with_options(
        book,
        note_id,
        task,
        model_override,
        &LlmTaskOptions::default(),
        None,
    )
}

/// `pin_key` is the PIN session's key, used only when the note is PIN-locked (see module doc).
pub fn prepare_cloud_prompt_with_options(
    book: &Book,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
    pin_key: Option<&BookKey>,
) -> CoreResult<CloudLlmPrompt> {
    let note = read_note_for_llm(book, &NoteId::parse(note_id)?, pin_key)?;
    prepare_cloud_prompt_for_note_with_options(book, &note, task, model_override, options)
}

/// Prepare a routed cloud prompt for a note that is not stored in the book (e.g. a transient
/// note wrapping an import chunk). The stored-note path above delegates here after `read_note`.
pub fn prepare_cloud_prompt_for_note_with_options(
    book: &Book,
    note: &Note,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> CoreResult<CloudLlmPrompt> {
    refuse_pin_locked_note(note)?;
    let model_ref =
        model_override.unwrap_or_else(|| task.model_ref(&book.config.llm.routing).clone());
    reject_non_cloud_route(task, &model_ref)?;
    let known_categories = known_categories(book)?;
    let (system, user) = prompts::build_with_options(task, note, &known_categories, options);

    Ok(CloudLlmPrompt {
        target_note_id: note.id.to_string(),
        task,
        provider: model_ref.provider,
        model: model_ref.model,
        system,
        user,
        output_contract: output_contract(task).to_string(),
        base_body_sha256: Some(note_body_sha256_hex(&note.body)),
        base_summary_sha256: Some(note_body_sha256_hex(&note.summary)),
    })
}

/// Wrap external provider output into a normal proposal. This keeps acceptance, audit labels, and
/// commentary-note behavior identical across local and cloud providers.
pub fn proposal_from_cloud_completion(
    book: &Book,
    completion: CloudLlmCompletion,
    pin_key: Option<&BookKey>,
) -> CoreResult<Proposal> {
    let target = NoteId::parse(&completion.target_note_id)?;
    // The note may have been PIN-locked while the provider was running: its result can then only
    // be kept (sealed) by a caller holding the key.
    read_note_for_llm(book, &target, pin_key)?;
    let model_ref = ModelRef::new(completion.provider, completion.model);
    reject_non_cloud_route(completion.task, &model_ref)?;
    let mut proposal = Proposal::new(target, completion.task, model_ref, completion.content, true);
    proposal.truncated = completion.truncated;
    proposal.base_body_sha256 = completion.base_body_sha256;
    proposal.base_summary_sha256 = completion.base_summary_sha256;
    Ok(proposal)
}

/// Generate a proposal using a caller-owned long-lived service. Tauri uses this path so the local
/// ONNX provider is loaded once and reused rather than rebuilt for every command.
pub fn generate_proposal_with_service(
    book: &Book,
    service: &LlmService,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
) -> CoreResult<Proposal> {
    generate_proposal_with_service_and_options(
        book,
        service,
        note_id,
        task,
        model_override,
        &LlmTaskOptions::default(),
        None,
    )
}

/// `pin_key` is the PIN session's key, used only when the note is PIN-locked (see module doc).
pub fn generate_proposal_with_service_and_options(
    book: &Book,
    service: &LlmService,
    note_id: &str,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
    pin_key: Option<&BookKey>,
) -> CoreResult<Proposal> {
    let note = read_note_for_llm(book, &NoteId::parse(note_id)?, pin_key)?;
    generate_proposal_for_note_with_service_and_options(
        book,
        service,
        &note,
        task,
        model_override,
        options,
    )
}

/// Generate a proposal for a note that is not stored in the book (e.g. a transient note wrapping
/// an import chunk). The stored-note path above delegates here after `read_note`.
pub fn generate_proposal_for_note_with_service_and_options(
    book: &Book,
    service: &LlmService,
    note: &Note,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: &LlmTaskOptions,
) -> CoreResult<Proposal> {
    refuse_pin_locked_note(note)?;
    let known_categories = known_categories(book)?;
    let mut proposal = match model_override {
        Some(model_ref) => service.generate_with_model_ref_and_options(
            task,
            model_ref,
            note,
            &known_categories,
            options,
        ),
        None => service.generate_with_options(task, note, &known_categories, options),
    }?;
    proposal.base_body_sha256 = Some(note_body_sha256_hex(&note.body));
    proposal.base_summary_sha256 = Some(note_body_sha256_hex(&note.summary));
    Ok(proposal)
}

/// The stored note as plaintext an LLM may read. A PIN-locked note is decrypted in memory with
/// `pin_key` (strictly: no stale-copy recovery, so a model never works from an older body); with no
/// key it is refused. The decrypted copy is never saved from here.
pub fn read_note_for_llm(
    book: &Book,
    note_id: &NoteId,
    pin_key: Option<&BookKey>,
) -> CoreResult<Note> {
    let stored = book.store.read_note(note_id)?;
    if !stored.is_pin_locked() {
        return Ok(stored);
    }
    match pin_key {
        Some(key) => crate::pinlock::decrypt_note(&stored, key),
        None => {
            refuse_pin_locked_note(&stored)?;
            Ok(stored)
        }
    }
}

/// A PIN-locked note's summary/body are ciphertext: prompting on them is meaningless, and any
/// result would land in clear text beside the encrypted note. Callers holding the PIN session key
/// decrypt first ([`read_note_for_llm`]); a transient (import) note is never locked.
pub(crate) fn refuse_pin_locked_note(note: &Note) -> CoreResult<()> {
    if note.is_pin_locked() {
        return Err(CoreError::Locked(
            "this note is PIN-locked; unlock it before running AI tools on it".to_string(),
        ));
    }
    Ok(())
}

/// Same digest format as the commentary merge base (`base_body_sha256`), so the two compare. Also
/// used for the summary hash (`base_summary_sha256`).
pub(crate) fn note_body_sha256_hex(body: &str) -> String {
    format!("{:x}", Sha256::digest(body.as_bytes()))
}

fn known_categories(book: &Book) -> CoreResult<Vec<String>> {
    Ok(book
        .store
        .categories()?
        .into_iter()
        .map(|c| c.name)
        .collect())
}

fn reject_non_cloud_route(task: LlmTask, model_ref: &ModelRef) -> CoreResult<()> {
    if model_ref.provider == crate::llm::selection::LOCAL_PROVIDER {
        return Err(CoreError::Llm(format!(
            "task {} routes to provider {}, not a cloud provider",
            task.as_str(),
            model_ref.provider
        )));
    }
    if model_ref.provider == "offline" {
        return Err(CoreError::Llm(format!(
            "task {} routes to unsupported provider offline; configure local or cloud/server LLM routing",
            task.as_str()
        )));
    }
    Ok(())
}

const LLM_TASKS: [LlmTask; 9] = [
    LlmTask::Summarize,
    LlmTask::FactCheck,
    LlmTask::DevilsAdvocate,
    LlmTask::Grammar,
    LlmTask::CategorySuggest,
    LlmTask::Rewrite,
    LlmTask::GenerateFromSummary,
    LlmTask::ImportSplit,
    LlmTask::Unify,
];

fn route_execution_mode(book: &Book, model_ref: &ModelRef) -> (LlmExecutionMode, bool) {
    if !book.config.llm.enabled {
        return (LlmExecutionMode::Disabled, false);
    }
    if model_ref.provider == crate::llm::selection::LOCAL_PROVIDER {
        if local_model_is_cached(book, &model_ref.model) {
            (LlmExecutionMode::Local, true)
        } else {
            (LlmExecutionMode::Unavailable, false)
        }
    } else if model_ref.provider == "offline" {
        (LlmExecutionMode::Unavailable, false)
    } else {
        (LlmExecutionMode::Cloud, true)
    }
}

fn local_model_is_cached(book: &Book, model_id: &str) -> bool {
    let Some(models_root) = book.models_root() else {
        return false;
    };
    let Some(model_manifest) = manifest::builtin(model_id) else {
        return false;
    };
    ModelCache::new(models_root).is_cached(&model_manifest)
}

fn output_contract(task: LlmTask) -> &'static str {
    match task {
        LlmTask::Summarize => "plain_text_summary",
        LlmTask::FactCheck => "plain_text_fact_check",
        LlmTask::DevilsAdvocate => "plain_text_counterargument",
        LlmTask::Grammar => "plain_text_revised_body",
        LlmTask::CategorySuggest => "comma_separated_categories",
        LlmTask::Rewrite => "plain_text_rewritten_body",
        LlmTask::GenerateFromSummary => "plain_text_generated_body",
        LlmTask::ImportSplit => "json_import_notes",
        LlmTask::Unify => "plain_text_unified_body",
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_body_archive_and_summary_staleness;
#[cfg(test)]
mod tests_pin_locked;
#[cfg(test)]
mod tests_results;
#[cfg(test)]
mod tests_summary_apply;
