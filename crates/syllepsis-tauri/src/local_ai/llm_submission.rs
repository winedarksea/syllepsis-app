//! Submitting a generation to the generation lane and waiting for it, bounded by a timeout and
//! stoppable through the job's [`LlmCancellationFlag`] (carried in its `LlmTaskOptions`).
//!
//! The timeout runs from when the lane starts the job, not from submission: a job queued behind
//! another long generation must not expire before it ever ran. While still queued, a cancel
//! returns at once and the lane later skips the job.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use crate::pin_session::PinKeySource;
use syllepsis_core::app::commands::MergeNotesRequest;
use syllepsis_core::config::ModelRef;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{
    LlmCancellationFlag, LlmTask, Proposal, LLM_GENERATION_CANCELLED_MESSAGE,
};
use syllepsis_core::model::Note;

use super::lanes::{lock_worker_state, Lane};
use super::LocalAiWorker;

/// What an LLM job runs over: a note stored in the book (loaded from disk by id when the job
/// executes), a transient note carried inline (import chunks that are not stored notes), or a
/// merge's participants, read from disk at pickup into the transient unify input.
pub(super) enum LlmJobPayload {
    Stored(String),
    Inline(Box<Note>),
    Unify(MergeNotesRequest),
}

pub(super) struct LlmJob {
    pub(super) book_root: PathBuf,
    pub(super) models_root: PathBuf,
    pub(super) payload: LlmJobPayload,
    pub(super) task: LlmTask,
    pub(super) model_override: Option<ModelRef>,
    pub(super) options: LlmTaskOptions,
    /// Resolved when the lane picks the job up, so a stored PIN-locked note is read only if the
    /// session is still unlocked then. `None` (or a relocked session) refuses a locked note.
    pub(super) pin_key_source: Option<PinKeySource>,
    /// Set by the lane when it picks the job up; the submitter's timeout counts from here.
    pub(super) started_running_at: Arc<OnceLock<Instant>>,
    pub(super) response: mpsc::SyncSender<Result<Proposal, String>>,
}

impl LlmJob {
    pub(super) fn cancellation(&self) -> &LlmCancellationFlag {
        &self.options.cancellation
    }
}

impl LocalAiWorker {
    /// Takes paths, not `&Book`, so callers release the book lock before blocking on a generation
    /// that can take minutes; the generation lane opens the book itself. `timeout` is the book's
    /// `llm.local_job_timeout_seconds`; cancel through `options.cancellation`. `pin_key_source` gives
    /// the PIN session key at pickup, needed only when the note is PIN-locked.
    #[allow(clippy::too_many_arguments)]
    pub fn submit_llm_path(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        note_id: String,
        task: LlmTask,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
        timeout: Duration,
        pin_key_source: Option<PinKeySource>,
    ) -> Result<Proposal, String> {
        self.submit_llm_job(
            book_root,
            models_root,
            LlmJobPayload::Stored(note_id),
            task,
            model_override,
            options,
            timeout,
            pin_key_source,
        )
    }

    /// Run an LLM task over a transient note that is not stored in the book (import chunks).
    #[allow(clippy::too_many_arguments)]
    pub fn submit_llm_inline_path(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        note: Note,
        task: LlmTask,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
        timeout: Duration,
    ) -> Result<Proposal, String> {
        self.submit_llm_job(
            book_root,
            models_root,
            LlmJobPayload::Inline(Box::new(note)),
            task,
            model_override,
            options,
            timeout,
            None,
        )
    }

    /// Draft a merge body ([`LlmTask::Unify`]). The participants are read when the lane picks the
    /// job up, each PIN-locked one only with the session key `pin_key_source` gives then.
    #[allow(clippy::too_many_arguments)]
    pub fn submit_llm_unify_path(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        merge: MergeNotesRequest,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
        timeout: Duration,
        pin_key_source: Option<PinKeySource>,
    ) -> Result<Proposal, String> {
        self.submit_llm_job(
            book_root,
            models_root,
            LlmJobPayload::Unify(merge),
            LlmTask::Unify,
            model_override,
            options,
            timeout,
            pin_key_source,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn submit_llm_job(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        payload: LlmJobPayload,
        task: LlmTask,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
        timeout: Duration,
        pin_key_source: Option<PinKeySource>,
    ) -> Result<Proposal, String> {
        let (response_tx, response_rx) = mpsc::sync_channel(1);
        let started_running_at = Arc::new(OnceLock::new());
        let cancellation = options.cancellation.clone();
        {
            let mut state = lock_worker_state(&self.shared);
            if !state.generation_lane_alive {
                return Err(Lane::Generation.stopped_message());
            }
            state.llm_jobs.push_back(LlmJob {
                book_root,
                models_root,
                payload,
                task,
                model_override,
                options,
                pin_key_source,
                started_running_at: Arc::clone(&started_running_at),
                response: response_tx,
            });
        }
        self.shared.wake.notify_all();
        wait_for_llm_response(
            &response_rx,
            &started_running_at,
            &cancellation,
            timeout,
            self.shared.timings.queued_llm_job_cancel_poll_interval,
        )
    }
}

/// Blocks until the lane answers, the job times out (counted from its start), or it is cancelled
/// while still queued. A timeout cancels the decode so the lane is freed for the next job.
fn wait_for_llm_response(
    response_rx: &mpsc::Receiver<Result<Proposal, String>>,
    started_running_at: &OnceLock<Instant>,
    cancellation: &LlmCancellationFlag,
    timeout: Duration,
    queued_cancel_poll_interval: Duration,
) -> Result<Proposal, String> {
    loop {
        let wait = match started_running_at.get() {
            Some(started) => {
                let remaining = timeout.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    cancellation.cancel();
                    return Err(local_job_timeout_message(timeout));
                }
                remaining
            }
            None if cancellation.is_cancelled() => {
                return Err(LLM_GENERATION_CANCELLED_MESSAGE.to_string());
            }
            None => queued_cancel_poll_interval,
        };
        match response_rx.recv_timeout(wait) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => continue,
            // A dead lane drops the queued sender, so this returns rather than blocking.
            Err(RecvTimeoutError::Disconnected) => return Err(Lane::Generation.stopped_message()),
        }
    }
}

pub(super) fn local_job_timeout_message(timeout: Duration) -> String {
    format!(
        "the local model did not finish within {} seconds (llm.local_job_timeout_seconds); the job was stopped",
        timeout.as_secs()
    )
}
