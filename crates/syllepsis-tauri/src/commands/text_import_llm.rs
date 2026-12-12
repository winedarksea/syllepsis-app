//! Import-split LLM job queue: run [`LlmTask::ImportSplit`] over text-import chunks.
//!
//! Chunks are not stored notes, so jobs wrap the chunk text in a transient note and go through
//! the inline-note payload path (local queue or cloud shell execution). Acceptance is entirely
//! client-side: the UI compares proposed notes against the deterministic preview per chunk and
//! commits whichever side wins through the unchanged `commit_text_import`.

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use ulid::Ulid;

use syllepsis_core::app::llm::QueuedLlmJobStatus;
use syllepsis_core::config::{LlmCategoryReplyLimits, ModelRef};
use syllepsis_core::llm::import_split_reply::{parse_import_split_response, ProposedImportNote};
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmCancellationFlag, LlmTask, Proposal};
use syllepsis_core::model::{Note, ObjectType};

use crate::book_lock::lock_book;
use crate::commands::cloud_llm;
use crate::commands::llm::{effective_llm_execution, EffectiveLlmExecution};
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportLlmChunkRequest {
    pub chunk_index: usize,
    #[serde(default)]
    pub heading: Option<String>,
    pub text: String,
    #[serde(default)]
    pub model_override: Option<ModelRef>,
    #[serde(default)]
    pub prompt_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportLlmJobResult {
    pub job_id: String,
    pub chunk_index: usize,
    pub status: QueuedLlmJobStatus,
    /// Parsed proposals. Empty with `error` set means the model replied but the reply did not
    /// parse — the UI keeps the deterministic side and shows `raw_output`.
    pub proposed: Vec<ProposedImportNote>,
    pub raw_output: Option<String>,
    pub error: Option<String>,
    /// Shared with the job's decode (local) or checked before sending (cloud); session state only.
    #[serde(skip)]
    pub cancellation: LlmCancellationFlag,
}

#[tauri::command]
pub fn enqueue_import_llm_chunk(
    app_handle: AppHandle,
    request: ImportLlmChunkRequest,
) -> Result<ImportLlmJobResult, String> {
    let state = app_handle.state::<AppState>();
    let job_id = Ulid::new().to_string();
    let initial = ImportLlmJobResult {
        job_id: job_id.clone(),
        chunk_index: request.chunk_index,
        status: QueuedLlmJobStatus::Queued,
        proposed: Vec::new(),
        raw_output: None,
        error: None,
        cancellation: LlmCancellationFlag::new(),
    };
    let cancellation = initial.cancellation.clone();
    state
        .import_llm_jobs
        .lock()
        .unwrap()
        .insert(job_id.clone(), initial.clone());

    tauri::async_runtime::spawn(run_import_llm_job(
        app_handle.clone(),
        job_id,
        request,
        cancellation,
    ));

    Ok(initial)
}

#[tauri::command]
pub fn get_import_llm_job(
    state: State<AppState>,
    job_id: String,
) -> Result<Option<ImportLlmJobResult>, String> {
    Ok(state.import_llm_jobs.lock().unwrap().get(&job_id).cloned())
}

/// Stop a queued or running import chunk job. Queued: it never sends the chunk anywhere. Running
/// locally: the decode stops within one token. Running in the cloud: the request already sent
/// finishes, and its reply is discarded. The job keeps `Cancelled`; its chunk keeps the
/// deterministic items. A job that already finished is returned unchanged (the import panel's
/// Cancel may race the last poll), so its result is kept.
#[tauri::command]
pub fn cancel_import_llm_job(
    state: State<AppState>,
    job_id: String,
) -> Result<ImportLlmJobResult, String> {
    cancel_import_job_record(&mut state.import_llm_jobs.lock().unwrap(), &job_id)
}

fn cancel_import_job_record(
    jobs: &mut HashMap<String, ImportLlmJobResult>,
    job_id: &str,
) -> Result<ImportLlmJobResult, String> {
    let job = jobs
        .get_mut(job_id)
        .ok_or_else(|| format!("unknown import LLM job: {job_id}"))?;
    match job.status {
        QueuedLlmJobStatus::Queued | QueuedLlmJobStatus::Running => {
            job.cancellation.cancel();
            job.status = QueuedLlmJobStatus::Cancelled;
            job.error = None;
            Ok(job.clone())
        }
        QueuedLlmJobStatus::Cancelled
        | QueuedLlmJobStatus::Complete
        | QueuedLlmJobStatus::Failed => Ok(job.clone()),
    }
}

#[tauri::command]
pub fn clear_import_llm_jobs(state: State<AppState>) {
    let mut jobs = state.import_llm_jobs.lock().unwrap();
    // A cleared job can no longer be cancelled by id, so stop every one still running first.
    for job in jobs.values() {
        job.cancellation.cancel();
    }
    jobs.clear();
}

async fn run_import_llm_job(
    app_handle: AppHandle,
    job_id: String,
    request: ImportLlmChunkRequest,
    cancellation: LlmCancellationFlag,
) {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        update_job(&state, &job_id, |job| {
            job.status = QueuedLlmJobStatus::Running;
        });
        match run_import_llm_job_inner(&state, &request, cancellation) {
            Ok((proposal, category_limits)) => {
                match parse_import_split_response(&proposal.content, &category_limits) {
                    Ok(proposed) => update_job(&state, &job_id, |job| {
                        job.status = QueuedLlmJobStatus::Complete;
                        job.proposed = proposed;
                        job.raw_output = Some(proposal.content.clone());
                        job.error = None;
                    }),
                    // The model answered but the reply did not parse: complete with the raw output
                    // visible so the user can fall back to the deterministic items.
                    Err(parse_error) => update_job(&state, &job_id, |job| {
                        job.status = QueuedLlmJobStatus::Complete;
                        job.raw_output = Some(proposal.content.clone());
                        job.error = Some(import_reply_error(parse_error, proposal.truncated));
                    }),
                }
            }
            Err(error) => update_job(&state, &job_id, |job| {
                job.status = QueuedLlmJobStatus::Failed;
                job.error = Some(error);
            }),
        }
    })
    .await;
    if let Err(error) = result {
        tracing::error!(error = %error, "import LLM job task failed");
    }
}

/// Returns the proposal plus the open book's category-reply limits, read when the job started so
/// the reply is parsed under the same book's settings.
fn run_import_llm_job_inner(
    state: &AppState,
    request: &ImportLlmChunkRequest,
    cancellation: LlmCancellationFlag,
) -> Result<(Proposal, LlmCategoryReplyLimits), String> {
    // Cancelled while queued: the chunk must not reach any model.
    cancellation.check().map_err(|error| error.to_string())?;
    let options = LlmTaskOptions {
        style_overrides: request
            .prompt_override
            .clone()
            .filter(|text| !text.trim().is_empty()),
        cancellation,
        ..Default::default()
    };
    let (note, category_limits) = transient_chunk_note(state, request)?;
    let proposal =
        match effective_llm_execution(state, LlmTask::ImportSplit, request.model_override.clone())?
        {
            EffectiveLlmExecution::Cloud { model_ref } => {
                cloud_llm::generate_cloud_proposal_for_inline_note(
                    state,
                    &note,
                    LlmTask::ImportSplit,
                    Some(model_ref),
                    &options,
                )
            }
            EffectiveLlmExecution::Local { model_ref } => {
                let (book_root, models_root, timeout) = {
                    let guard = lock_book(&state.book);
                    let book = guard
                        .as_ref()
                        .ok_or_else(|| "no book is open".to_string())?;
                    let models_root = book
                        .models_root()
                        .ok_or_else(|| "local model directory unavailable".to_string())?
                        .to_path_buf();
                    (
                        book.root.clone(),
                        models_root,
                        Duration::from_secs(book.config.llm.local_job_timeout_seconds),
                    )
                };
                state.local_ai.submit_llm_inline_path(
                    book_root,
                    models_root,
                    note,
                    LlmTask::ImportSplit,
                    Some(model_ref),
                    options,
                    timeout,
                )
            }
        }?;
    Ok((proposal, category_limits))
}

/// Wrap the chunk text in a note that exists only for prompt construction (title: the chunk's
/// heading, if any; body: the chunk verbatim), alongside the book's category-reply limits.
fn transient_chunk_note(
    state: &AppState,
    request: &ImportLlmChunkRequest,
) -> Result<(Note, LlmCategoryReplyLimits), String> {
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    // The title is sent as the chunk's section heading, so only a real heading fills it.
    let title = request.heading.clone().unwrap_or_default();
    let mut note = Note::new(
        ObjectType::Note,
        title.trim(),
        book.config.markdown.dialect_version.clone(),
    );
    note.body = request.text.clone();
    Ok((note, book.config.llm.category_reply_limits.clone()))
}

/// A reply cut off at the output limit cannot parse as JSON; say so, since the remedy (a smaller
/// chunk) differs from that of a malformed reply.
fn import_reply_error(parse_error: String, truncated: bool) -> String {
    if truncated {
        format!(
            "the model's reply was cut off at its output limit, so it could not be read \
             ({parse_error}). Use a smaller chunk size and try again."
        )
    } else {
        parse_error
    }
}

/// `Cancelled` is final: a late reply, parse result or "cancelled" error never replaces it.
fn update_job(state: &AppState, job_id: &str, apply: impl FnOnce(&mut ImportLlmJobResult)) {
    if let Some(job) = state.import_llm_jobs.lock().unwrap().get_mut(job_id) {
        if job.status != QueuedLlmJobStatus::Cancelled {
            apply(job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(status: QueuedLlmJobStatus) -> ImportLlmJobResult {
        ImportLlmJobResult {
            job_id: "job".into(),
            chunk_index: 0,
            status,
            proposed: Vec::new(),
            raw_output: None,
            error: None,
            cancellation: LlmCancellationFlag::new(),
        }
    }

    #[test]
    fn cancelling_a_live_import_job_raises_its_flag_and_a_finished_one_is_left_alone() {
        for status in [QueuedLlmJobStatus::Queued, QueuedLlmJobStatus::Running] {
            let mut jobs = HashMap::from([("job".to_string(), job(status))]);
            let cancelled = cancel_import_job_record(&mut jobs, "job").unwrap();
            assert_eq!(cancelled.status, QueuedLlmJobStatus::Cancelled);
            assert!(jobs["job"].cancellation.is_cancelled());
        }
        let mut jobs = HashMap::from([("job".to_string(), job(QueuedLlmJobStatus::Complete))]);
        let finished = cancel_import_job_record(&mut jobs, "job").unwrap();
        assert_eq!(finished.status, QueuedLlmJobStatus::Complete);
        assert!(!jobs["job"].cancellation.is_cancelled());
        assert!(cancel_import_job_record(&mut jobs, "missing").is_err());
    }

    #[test]
    fn a_truncated_unparseable_reply_names_the_output_limit_and_the_remedy() {
        let truncated = import_reply_error("could not parse".into(), true);
        assert!(truncated.contains("output limit"), "{truncated}");
        assert!(truncated.contains("smaller chunk size"), "{truncated}");
        assert_eq!(
            import_reply_error("could not parse".into(), false),
            "could not parse"
        );
    }

    #[test]
    fn a_cancelled_import_job_never_reaches_a_model() {
        let state = AppState::new();
        let request = ImportLlmChunkRequest {
            chunk_index: 0,
            heading: None,
            text: "chunk".into(),
            model_override: None,
            prompt_override: None,
        };
        let cancellation = LlmCancellationFlag::new();
        cancellation.cancel();

        // No book is open either: the cancel check must come first.
        let error = run_import_llm_job_inner(&state, &request, cancellation).unwrap_err();

        assert!(error.contains("cancelled"), "{error}");
    }
}
