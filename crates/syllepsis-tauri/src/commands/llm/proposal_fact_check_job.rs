//! A queued fact-check of a proposal (`for_proposal_id`): the fact-check gate's check. It must
//! judge the proposed text, so the prompt is built from a transient note carrying the proposal's
//! body (core `fact_check_input_note_for_proposal`) and run through the inline-note paths that
//! import already uses. The stored verdict is bound to that text's hash by core.
//!
//! A PIN-locked parent or sealed proposal is read with the session key looked up when the job
//! starts; the local lane then holds the plaintext until pickup, and the store step looks the key
//! up again, so a session relocked meanwhile still keeps the result from being stored.

use std::path::Path;

use syllepsis_core::app::llm as app;
use syllepsis_core::id::NoteId;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal};
use syllepsis_core::model::Note;

use super::queued_jobs::refuse_cancelled_job;
use super::{
    effective_llm_execution, local_ai_paths_for_job_book, require_job_book, EffectiveLlmExecution,
};
use crate::book_lock::lock_book;
use crate::commands::cloud_llm;
use crate::commands::pinlock::session_key_for_book;
use crate::state::AppState;

pub(super) fn run_proposal_fact_check_job(
    state: &AppState,
    request: &app::QueuedLlmJobRequest,
    proposal_id: &str,
    options: &LlmTaskOptions,
    job_book_root: &Path,
) -> Result<Proposal, String> {
    let input_note = proposal_fact_check_input(state, request, proposal_id, job_book_root)?;
    match effective_llm_execution(state, LlmTask::FactCheck, request.model_override.clone())? {
        EffectiveLlmExecution::Cloud { model_ref } => {
            cloud_llm::generate_cloud_proposal_for_inline_note(
                state,
                &input_note,
                LlmTask::FactCheck,
                Some(model_ref),
                options,
            )
        }
        EffectiveLlmExecution::Local { model_ref } => {
            refuse_cancelled_job(options)?;
            let (book_root, models_root, timeout, _book_id) =
                local_ai_paths_for_job_book(state, job_book_root)?;
            state.local_ai.submit_llm_inline_path(
                book_root,
                models_root,
                input_note,
                LlmTask::FactCheck,
                Some(model_ref),
                options.clone(),
                timeout,
            )
        }
    }
}

/// `for_proposal_id` is only meaningful for a fact-check: any other task would store a result
/// claiming to approve a proposal it never judged.
fn proposal_fact_check_input(
    state: &AppState,
    request: &app::QueuedLlmJobRequest,
    proposal_id: &str,
    job_book_root: &Path,
) -> Result<Note, String> {
    if request.task != LlmTask::FactCheck {
        return Err(format!(
            "only a fact-check can be run for a proposal, not {}",
            request.task.as_str()
        ));
    }
    let target_note_id = NoteId::parse(&request.target_note_id).map_err(|e| e.to_string())?;
    let proposal_id = NoteId::parse(proposal_id).map_err(|e| e.to_string())?;
    let guard = lock_book(&state.book);
    let book = require_job_book(guard.as_ref(), job_book_root)?;
    let pin_key = session_key_for_book(state, book);
    app::fact_check_input_note_for_proposal(book, &target_note_id, &proposal_id, pin_key.as_ref())
        .map_err(|error| error.to_string())
}
