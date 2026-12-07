//! AI unify job queue (decision 3): run [`LlmTask::Unify`] over a merge's participants and hand
//! the drafted body back to the merge preview. Like import-split jobs, the result lives only in
//! this session's job record and is never stored as commentary; the preview puts it in its
//! editable body and the merge commit writes it.
//!
//! The job binds to the book it was queued in (`book_root`): it reads the notes and records its
//! draft only while that book is open. The participants are read at the step that sends them (the
//! local lane at pickup, the cloud path just before sending), each PIN-locked one only with the
//! session key looked up then (WU9). The preview discards the record once it has the draft, so the
//! text does not outlive the preview.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use ulid::Ulid;

use syllepsis_core::app::commands::MergeNotesRequest;
use syllepsis_core::app::llm::unify::unify_draft_body;
use syllepsis_core::app::llm::QueuedLlmJobStatus;
use syllepsis_core::config::ModelRef;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmCancellationFlag, LlmTask, Proposal};

use crate::book_lock::lock_book;
use crate::commands::cloud_llm;
use crate::commands::llm::{
    effective_llm_execution, local_ai_paths_for_job_book, require_job_book, EffectiveLlmExecution,
};
use crate::pin_session::PinKeySource;
use crate::state::AppState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeUnifyJobRequest {
    pub target_note_id: String,
    pub source_note_ids: Vec<String>,
    #[serde(default)]
    pub model_override: Option<ModelRef>,
}

impl MergeUnifyJobRequest {
    fn merge(&self) -> MergeNotesRequest {
        MergeNotesRequest {
            target_note_id: self.target_note_id.clone(),
            source_note_ids: self.source_note_ids.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MergeUnifyJobResult {
    pub job_id: String,
    pub target_note_id: String,
    pub source_note_ids: Vec<String>,
    pub status: QueuedLlmJobStatus,
    /// The drafted body, set when the job completes.
    pub draft_body: Option<String>,
    /// The model stopped at its output limit, so the draft is incomplete.
    pub truncated: bool,
    pub error: Option<String>,
    /// Shared with the job's decode (local) or checked before sending (cloud); session state only.
    #[serde(skip)]
    pub cancellation: LlmCancellationFlag,
    /// The book the job was queued in.
    #[serde(skip)]
    pub book_root: PathBuf,
}

#[tauri::command]
pub fn enqueue_merge_unify_job(
    app_handle: AppHandle,
    request: MergeUnifyJobRequest,
) -> Result<MergeUnifyJobResult, String> {
    let state = app_handle.state::<AppState>();
    let book_root = lock_book(&state.book)
        .as_ref()
        .map(|book| book.root.clone())
        .ok_or_else(|| "no book is open".to_string())?;
    let initial = MergeUnifyJobResult {
        job_id: Ulid::new().to_string(),
        target_note_id: request.target_note_id.clone(),
        source_note_ids: request.source_note_ids.clone(),
        status: QueuedLlmJobStatus::Queued,
        draft_body: None,
        truncated: false,
        error: None,
        cancellation: LlmCancellationFlag::new(),
        book_root,
    };
    state
        .merge_unify_jobs
        .lock()
        .unwrap()
        .insert(initial.job_id.clone(), initial.clone());
    tauri::async_runtime::spawn(run_merge_unify_job(
        app_handle.clone(),
        initial.job_id.clone(),
        request,
        initial.cancellation.clone(),
        initial.book_root.clone(),
    ));
    Ok(initial)
}

#[tauri::command]
pub fn get_merge_unify_job(
    state: State<AppState>,
    job_id: String,
) -> Result<Option<MergeUnifyJobResult>, String> {
    Ok(state.merge_unify_jobs.lock().unwrap().get(&job_id).cloned())
}

/// Stop a queued or running unify job. Queued: no note is read or sent. Running locally: the
/// decode stops within one token. Running in the cloud: the request already sent finishes and its
/// reply is discarded. A finished job is returned unchanged (Cancel may race the last poll).
#[tauri::command]
pub fn cancel_merge_unify_job(
    state: State<AppState>,
    job_id: String,
) -> Result<MergeUnifyJobResult, String> {
    cancel_merge_unify_job_record(&mut state.merge_unify_jobs.lock().unwrap(), &job_id)
}

/// Forget a job (the preview took its draft or closed), cancelling it first if still live so a
/// late draft is neither sent nor kept.
#[tauri::command]
pub fn discard_merge_unify_job(state: State<AppState>, job_id: String) {
    if let Some(job) = state.merge_unify_jobs.lock().unwrap().remove(&job_id) {
        job.cancellation.cancel();
    }
}

pub(crate) fn cancel_merge_unify_job_record(
    jobs: &mut HashMap<String, MergeUnifyJobResult>,
    job_id: &str,
) -> Result<MergeUnifyJobResult, String> {
    let job = jobs
        .get_mut(job_id)
        .ok_or_else(|| format!("unknown unify job: {job_id}"))?;
    if matches!(
        job.status,
        QueuedLlmJobStatus::Queued | QueuedLlmJobStatus::Running
    ) {
        job.cancellation.cancel();
        job.status = QueuedLlmJobStatus::Cancelled;
        job.error = None;
    }
    Ok(job.clone())
}

async fn run_merge_unify_job(
    app_handle: AppHandle,
    job_id: String,
    request: MergeUnifyJobRequest,
    cancellation: LlmCancellationFlag,
    book_root: PathBuf,
) {
    let failure_app_handle = app_handle.clone();
    let failure_job_id = job_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        update_merge_unify_job(&state, &job_id, |job| {
            job.status = QueuedLlmJobStatus::Running;
        });
        let outcome = run_merge_unify_job_inner(&state, &request, cancellation, &book_root);
        update_merge_unify_job(&state, &job_id, |job| match outcome {
            Ok((draft_body, truncated)) => {
                job.status = QueuedLlmJobStatus::Complete;
                job.draft_body = Some(draft_body);
                job.truncated = truncated;
                job.error = None;
            }
            Err(error) => {
                job.status = QueuedLlmJobStatus::Failed;
                job.error = Some(error);
            }
        });
    })
    .await;
    // A panic in the blocking task must not leave the preview polling a Running job forever.
    if let Err(error) = result {
        tracing::error!(error = %error, job_id = %failure_job_id, "unify job task failed");
        update_merge_unify_job(
            &failure_app_handle.state::<AppState>(),
            &failure_job_id,
            |job| {
                job.status = QueuedLlmJobStatus::Failed;
                job.error = Some(format!("the AI draft failed unexpectedly: {error}"));
            },
        );
    }
}

/// The drafted body and whether it was cut off at the output limit.
pub(crate) fn run_merge_unify_job_inner(
    state: &AppState,
    request: &MergeUnifyJobRequest,
    cancellation: LlmCancellationFlag,
    job_book_root: &Path,
) -> Result<(String, bool), String> {
    // Cancelled while queued: no note may be read, let alone sent.
    cancellation.check().map_err(|error| error.to_string())?;
    // Routing reads the open book's config, so it must be the job's book.
    require_job_book(lock_book(&state.book).as_ref(), job_book_root)?;
    let options = LlmTaskOptions {
        cancellation: cancellation.clone(),
        ..Default::default()
    };
    let merge = request.merge();
    let proposal = generate_unify_proposal(state, &merge, request, &options, job_book_root)?;
    // A cancel that raced the finish wins, and a draft read from another book is not shown.
    cancellation.check().map_err(|error| error.to_string())?;
    require_job_book(lock_book(&state.book).as_ref(), job_book_root)?;
    let draft_body = unify_draft_body(&proposal.content).map_err(|error| error.to_string())?;
    Ok((draft_body, proposal.truncated))
}

fn generate_unify_proposal(
    state: &AppState,
    merge: &MergeNotesRequest,
    request: &MergeUnifyJobRequest,
    options: &LlmTaskOptions,
    job_book_root: &Path,
) -> Result<Proposal, String> {
    match effective_llm_execution(state, LlmTask::Unify, request.model_override.clone())? {
        // The cloud path checks the flag again after building the prompt, just before sending.
        EffectiveLlmExecution::Cloud { model_ref } => cloud_llm::generate_cloud_unify_proposal(
            state,
            job_book_root,
            merge,
            Some(model_ref),
            options,
        ),
        EffectiveLlmExecution::Local { model_ref } => {
            options
                .cancellation
                .check()
                .map_err(|error| error.to_string())?;
            let (book_root, models_root, timeout, book_id) =
                local_ai_paths_for_job_book(state, job_book_root)?;
            state.local_ai.submit_llm_unify_path(
                book_root,
                models_root,
                merge.clone(),
                Some(model_ref),
                options.clone(),
                timeout,
                Some(PinKeySource::new(Arc::clone(&state.pin_session), book_id)),
            )
        }
    }
}

/// `Cancelled` is final: a late draft or "cancelled" error never replaces it.
fn update_merge_unify_job(
    state: &AppState,
    job_id: &str,
    apply: impl FnOnce(&mut MergeUnifyJobResult),
) {
    if let Some(job) = state.merge_unify_jobs.lock().unwrap().get_mut(job_id) {
        if job.status != QueuedLlmJobStatus::Cancelled {
            apply(job);
        }
    }
}

#[cfg(test)]
#[path = "merge_unify_llm_tests.rs"]
mod tests;
