//! Queued LLM jobs: enqueue, poll, dismiss, and the background runner.
//!
//! Every finished job is stored as a commentary proposal on its target note (core
//! `store_llm_result_as_commentary`); with `auto_accept` on, core applies it through the same
//! path as a manual accept. There is no separate "apply the job result" command.
//!
//! PIN-locked notes (decision 6): the job takes the PIN session key once, when it starts. With it
//! a locked note is read in memory and its result stored sealed; without it the job fails before
//! the note is read. A locked note's result text is not kept in the in-memory job record either.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use ulid::Ulid;

use syllepsis_core::app::llm::{
    self as app, QueuedLlmJobRequest, QueuedLlmJobResult, QueuedLlmJobStatus,
};
use syllepsis_core::llm::prompts::{LlmTaskOptions, PromptStyleCard};
use syllepsis_core::llm::Proposal;
use syllepsis_core::pinlock::BookKey;
use syllepsis_core::storage::NoteStore;

use super::{
    effective_llm_execution, local_ai_paths_for_job_book, require_job_book, EffectiveLlmExecution,
};
use crate::book_lock::lock_book;
use crate::commands::pinlock::session_key_for_book;
use crate::commands::{cloud_llm, style_cards};
use crate::state::{AppState, QueuedLlmJobRecord};

/// Where a finished job's result ended up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct StoredJobResult {
    pub(super) commentary_id: String,
    pub(super) auto_applied: bool,
    /// Set when core auto-applied the result to this note.
    pub(super) auto_applied_note_id: Option<String>,
}

/// Emitted with `{ note_id }` after a job auto-applies its result. An editor open on that note
/// still shows the old text and would autosave it over the applied result, so it must reload
/// (or, with unsaved edits, ask the user) when it hears this.
pub const NOTE_UPDATED_EVENT: &str = "note-updated";

#[derive(Clone, Serialize)]
struct NoteUpdatedPayload {
    note_id: String,
}

/// Tell open editors that `note_id` changed on disk (see [`NOTE_UPDATED_EVENT`]). A failed emit
/// is logged: the change itself is already saved.
pub(crate) fn emit_note_updated(app_handle: &AppHandle, note_id: String) {
    if let Err(error) = app_handle.emit(NOTE_UPDATED_EVENT, NoteUpdatedPayload { note_id }) {
        tracing::warn!(error = %error, "failed to emit note-updated event");
    }
}

#[tauri::command]
pub fn enqueue_llm_job(
    app_handle: AppHandle,
    request: QueuedLlmJobRequest,
) -> Result<QueuedLlmJobResult, String> {
    let state = app_handle.state::<AppState>();
    let job_id = Ulid::new().to_string();
    let book_root = open_book_root(&state)?;
    let options = task_options_with_style_card(&state, &request)?;
    let initial = QueuedLlmJobResult {
        job_id: job_id.clone(),
        status: QueuedLlmJobStatus::Queued,
        target_note_id: request.target_note_id.clone(),
        task: request.task,
        proposal: None,
        commentary_id: None,
        auto_applied: false,
        error: None,
    };
    state.llm_jobs.lock().unwrap().insert(
        job_id.clone(),
        QueuedLlmJobRecord {
            result: initial.clone(),
            options: options.clone(),
            dismissed: false,
            book_root: book_root.clone(),
        },
    );

    tauri::async_runtime::spawn(run_queued_llm_job(
        app_handle, job_id, request, options, book_root,
    ));

    Ok(initial)
}

#[tauri::command]
pub fn list_llm_jobs(state: State<AppState>) -> Vec<QueuedLlmJobResult> {
    let mut jobs = state
        .llm_jobs
        .lock()
        .unwrap()
        .values()
        .filter(|record| !record.dismissed)
        .map(|record| record.result.clone())
        .collect::<Vec<_>>();
    jobs.sort_by(|a, b| a.job_id.cmp(&b.job_id));
    jobs
}

/// List all LLM jobs including dismissed ones, for the history panel.
#[tauri::command]
pub fn list_all_llm_jobs(state: State<AppState>) -> Vec<QueuedLlmJobResult> {
    let mut jobs = state
        .llm_jobs
        .lock()
        .unwrap()
        .values()
        .map(|record| record.result.clone())
        .collect::<Vec<_>>();
    jobs.sort_by(|a, b| b.job_id.cmp(&a.job_id));
    jobs
}

#[tauri::command]
pub fn get_llm_job(
    state: State<AppState>,
    job_id: String,
) -> Result<Option<QueuedLlmJobResult>, String> {
    Ok(state
        .llm_jobs
        .lock()
        .unwrap()
        .get(&job_id)
        .filter(|record| !record.dismissed)
        .map(|record| record.result.clone()))
}

/// Stop a queued or running job. A job cancelled before it starts never reads the note or sends
/// it anywhere. A running local decode stops within one token; a cloud request already sent
/// cannot be interrupted, so its reply is discarded. A cancel that lands while the finished
/// result is being stored is too late: the result stays stored (and may have been auto-applied),
/// and the job keeps `Cancelled` with an error saying so and the commentary id.
#[tauri::command]
pub fn cancel_llm_job(
    state: State<AppState>,
    job_id: String,
) -> Result<QueuedLlmJobResult, String> {
    cancel_job_record(&mut state.llm_jobs.lock().unwrap(), &job_id)
}

pub(super) fn cancel_job_record(
    jobs: &mut std::collections::HashMap<String, QueuedLlmJobRecord>,
    job_id: &str,
) -> Result<QueuedLlmJobResult, String> {
    let record = jobs
        .get_mut(job_id)
        .ok_or_else(|| format!("unknown LLM job: {job_id}"))?;
    match record.result.status {
        QueuedLlmJobStatus::Queued | QueuedLlmJobStatus::Running => {
            record.options.cancellation.cancel();
            record.result.status = QueuedLlmJobStatus::Cancelled;
            record.result.error = None;
            Ok(record.result.clone())
        }
        QueuedLlmJobStatus::Cancelled => Ok(record.result.clone()),
        QueuedLlmJobStatus::Complete | QueuedLlmJobStatus::Failed => Err(format!(
            "LLM job {job_id} has already finished; dismiss it instead"
        )),
    }
}

fn open_book_root(state: &AppState) -> Result<PathBuf, String> {
    let guard = lock_book(&state.book);
    guard
        .as_ref()
        .map(|book| book.root.clone())
        .ok_or_else(|| "no book is open".to_string())
}

#[tauri::command]
pub fn dismiss_llm_job_result(state: State<AppState>, job_id: String) -> Result<(), String> {
    let mut jobs = state.llm_jobs.lock().unwrap();
    let record = jobs
        .get_mut(&job_id)
        .ok_or_else(|| format!("unknown LLM job: {job_id}"))?;
    record.dismissed = true;
    Ok(())
}

fn task_options_with_style_card(
    state: &AppState,
    request: &QueuedLlmJobRequest,
) -> Result<LlmTaskOptions, String> {
    let mut options = request.task_options();
    let Some(style_card_id) = &request.style_card_id else {
        return Ok(options);
    };
    let guard = lock_book(&state.book);
    let book = guard
        .as_ref()
        .ok_or_else(|| "no book is open".to_string())?;
    let Some(card) = style_cards::style_card_for_book(&book.root, style_card_id)? else {
        return Err(format!("style card not found: {style_card_id}"));
    };
    options.style_card = Some(PromptStyleCard {
        id: card.id,
        name: card.name,
        short_description: card.short_description,
        verbosity: card.verbosity,
        perspective: card.perspective,
        reading_level: card.reading_level,
        voice: card.voice,
        patterns: card
            .patterns
            .into_iter()
            .map(|pattern| pattern.text)
            .collect(),
        exemplars: card
            .exemplars
            .into_iter()
            .map(|exemplar| exemplar.text)
            .collect(),
    });
    Ok(options)
}

async fn run_queued_llm_job(
    app_handle: AppHandle,
    job_id: String,
    request: QueuedLlmJobRequest,
    options: LlmTaskOptions,
    book_root: PathBuf,
) {
    let failure_app_handle = app_handle.clone();
    let failure_job_id = job_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        update_job_status(&state, &job_id, QueuedLlmJobStatus::Running, None, None);
        // Taken once: a result read with this key is sealed with it, even if the session relocks
        // while a slow provider runs (sealing reveals nothing).
        let pin_key = job_pin_key(&state, &book_root);
        let pin_key = pin_key.as_ref();
        match run_queued_llm_job_inner(&state, &request, &options, &book_root, pin_key) {
            // A cancel that raced the finish wins: the user asked for nothing to be stored.
            Ok(_) if options.cancellation.is_cancelled() => {}
            Ok(proposal) => {
                let stored = store_job_result(
                    &state, &request, &job_id, &proposal, &options, &book_root, pin_key,
                );
                let proposal = proposal_for_job_record(&state, &book_root, proposal);
                match stored {
                    Ok(stored) => {
                        let auto_applied_note_id = stored.auto_applied_note_id.clone();
                        complete_job(&state, &job_id, proposal, stored);
                        if let Some(note_id) = auto_applied_note_id {
                            emit_note_updated(&app_handle, note_id);
                        }
                    }
                    Err(error) => update_job_status(
                        &state,
                        &job_id,
                        QueuedLlmJobStatus::Failed,
                        proposal,
                        Some(error),
                    ),
                }
            }
            Err(error) => update_job_status(
                &state,
                &job_id,
                QueuedLlmJobStatus::Failed,
                None,
                Some(error),
            ),
        }
    })
    .await;
    // A panic in the blocking task must not leave the job showing as Running forever.
    if let Err(error) = result {
        tracing::error!(error = %error, job_id = %failure_job_id, "queued LLM job task failed");
        update_job_status(
            &failure_app_handle.state::<AppState>(),
            &failure_job_id,
            QueuedLlmJobStatus::Failed,
            None,
            Some(format!("LLM job failed unexpectedly: {error}")),
        );
    }
}

/// The PIN session key, if the session is unlocked for the job's book (which must still be open).
pub(super) fn job_pin_key(state: &AppState, job_book_root: &Path) -> Option<BookKey> {
    let guard = lock_book(&state.book);
    let book = require_job_book(guard.as_ref(), job_book_root).ok()?;
    session_key_for_book(state, book)
}

/// The proposal as the in-memory job record may keep it: `None` for a PIN-locked target, whose
/// result lives only in its sealed commentary and must not outlive the session in clear.
pub(super) fn proposal_for_job_record(
    state: &AppState,
    job_book_root: &Path,
    proposal: Proposal,
) -> Option<Proposal> {
    let guard = lock_book(&state.book);
    let target_is_readable_in_clear = require_job_book(guard.as_ref(), job_book_root)
        .and_then(|book| {
            book.store
                .read_note(&proposal.target)
                .map_err(|error| error.to_string())
        })
        .is_ok_and(|note| !note.is_pin_locked());
    target_is_readable_in_clear.then_some(proposal)
}

pub(super) fn run_queued_llm_job_inner(
    state: &AppState,
    request: &QueuedLlmJobRequest,
    options: &LlmTaskOptions,
    job_book_root: &Path,
    pin_key: Option<&BookKey>,
) -> Result<Proposal, String> {
    // A job cancelled while queued must not read the note, let alone send it to a provider.
    refuse_cancelled_job(options)?;
    // Routing reads the open book's config, so it must be the job's book.
    require_job_book(lock_book(&state.book).as_ref(), job_book_root)?;
    match effective_llm_execution(state, request.task, request.model_override.clone())? {
        // The cloud path checks the flag again after building the prompt, just before sending.
        EffectiveLlmExecution::Cloud { model_ref } => cloud_llm::generate_cloud_proposal_for_state(
            state,
            job_book_root,
            request.target_note_id.clone(),
            request.task,
            Some(model_ref),
            options,
            pin_key,
        ),
        EffectiveLlmExecution::Local { model_ref } => {
            refuse_cancelled_job(options)?;
            let (book_root, models_root, timeout) =
                local_ai_paths_for_job_book(state, job_book_root)?;
            state.local_ai.submit_llm_path(
                book_root,
                models_root,
                request.target_note_id.clone(),
                request.task,
                Some(model_ref),
                options.clone(),
                timeout,
                pin_key.cloned(),
            )
        }
    }
}

/// Store the proposal as commentary (core may auto-apply it). An auto-applied body is a real
/// note change, so derived data is refreshed exactly as after a manual accept.
pub(super) fn store_job_result(
    state: &AppState,
    request: &QueuedLlmJobRequest,
    job_id: &str,
    proposal: &Proposal,
    options: &LlmTaskOptions,
    job_book_root: &Path,
    pin_key: Option<&BookKey>,
) -> Result<StoredJobResult, String> {
    let guard = lock_book(&state.book);
    let book = require_job_book(guard.as_ref(), job_book_root)?;
    // Last check before writing; the run loop leaves the job `Cancelled` on this error.
    refuse_cancelled_job(options)?;
    let approves_id = request
        .for_proposal_id
        .as_deref()
        .map(syllepsis_core::id::NoteId::parse)
        .transpose()
        .map_err(|error| error.to_string())?;
    let stored = app::store_llm_result_as_commentary_with_pin_key(
        book,
        proposal,
        Some(job_id),
        approves_id.as_ref(),
        pin_key,
    )
    .map_err(|error| error.to_string())?;
    if let Some(updated) = &stored.auto_applied_note {
        let _ = state.local_ai.enqueue_note(book, updated.id.clone(), false);
        state.invalidate_graph_corpus();
    }
    Ok(StoredJobResult {
        commentary_id: stored.commentary.id,
        auto_applied: stored.auto_applied_note.is_some(),
        auto_applied_note_id: stored
            .auto_applied_note
            .as_ref()
            .map(|note| note.id.to_string()),
    })
}

pub(super) fn refuse_cancelled_job(options: &LlmTaskOptions) -> Result<(), String> {
    options
        .cancellation
        .check()
        .map_err(|error| error.to_string())
}

/// Shown on a job whose cancel arrived while its result was being stored.
pub(super) const CANCELLED_AFTER_STORING_MESSAGE: &str =
    "cancelled too late: the result had already been stored as a proposal";

fn complete_job(
    state: &AppState,
    job_id: &str,
    proposal: Option<Proposal>,
    stored: StoredJobResult,
) {
    if let Some(record) = state.llm_jobs.lock().unwrap().get_mut(job_id) {
        record_stored_result(record, proposal, stored);
    }
}

/// A cancel that raced the store keeps its `Cancelled` status, but the record still says where
/// the stored result went so the user can find (and dismiss or undo) it.
pub(super) fn record_stored_result(
    record: &mut QueuedLlmJobRecord,
    proposal: Option<Proposal>,
    stored: StoredJobResult,
) {
    if record.result.status == QueuedLlmJobStatus::Cancelled {
        record.result.error = Some(CANCELLED_AFTER_STORING_MESSAGE.to_string());
    } else {
        record.result.status = QueuedLlmJobStatus::Complete;
        record.result.error = None;
    }
    record.result.proposal = proposal;
    record.result.commentary_id = Some(stored.commentary_id);
    record.result.auto_applied = stored.auto_applied;
}

fn update_job_status(
    state: &AppState,
    job_id: &str,
    status: QueuedLlmJobStatus,
    proposal: Option<Proposal>,
    error: Option<String>,
) {
    if let Some(record) = state.llm_jobs.lock().unwrap().get_mut(job_id) {
        // Cancelled is final: the decode's "cancelled" error or a late failure must not
        // replace it.
        if record.result.status == QueuedLlmJobStatus::Cancelled {
            return;
        }
        record.result.status = status;
        if proposal.is_some() {
            record.result.proposal = proposal;
        }
        record.result.error = error;
    }
}
