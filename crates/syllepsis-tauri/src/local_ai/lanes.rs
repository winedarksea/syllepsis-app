//! The two worker threads behind `LocalAiWorker`.
//!
//! - The generation lane runs LLM jobs only. A generation can take minutes.
//! - The embedding lane runs search-query embeddings first, then background note embeddings.
//!   Queries never wait behind a generation. Note embeddings do wait while a generation is
//!   queued or running, so background work does not slow down what the user asked for.
//!
//! Every job runs under `catch_unwind`: a panicking job answers its caller with an error and the
//! lane keeps serving. If a lane thread dies anyway (including a panicking runner factory, since
//! the runner is built after the guard), `LaneExitGuard` marks it dead and drops every queued
//! reply sender, so waiting callers get `Err` from `recv()` instead of blocking.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

use chrono::Utc;
use syllepsis_core::llm::LLM_GENERATION_CANCELLED_MESSAGE;

use super::device_conditions::DeviceConditions;
use super::query_warm_up::QueryJobPurpose;
use super::runners::{EmbeddingLaneRunner, LlmLaneRunner, NoteEmbedOutcome};
use super::status::{policy_note_block_reason, waiting_for_free_memory};
use super::{
    model_unavailable, note_job_key, LocalAiFailure, NoteEmbeddedEvent, NoteJob, QueryJob, Shared,
    WorkerState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lane {
    Generation,
    Embedding,
}

impl Lane {
    pub(super) fn thread_name(self) -> &'static str {
        match self {
            Lane::Generation => "syllepsis-local-ai-generation",
            Lane::Embedding => "syllepsis-local-ai-embedding",
        }
    }

    pub(super) fn stopped_message(self) -> String {
        match self {
            Lane::Generation => "local AI generation worker stopped".into(),
            Lane::Embedding => "local AI embedding worker stopped".into(),
        }
    }
}

/// The worker state stays usable after a panic elsewhere: every field is valid on its own, and a
/// poisoned lock must not take both lanes and every command down with it.
pub(super) fn lock_worker_state(shared: &Shared) -> MutexGuard<'_, WorkerState> {
    shared
        .state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn wait_for_wake<'a>(
    shared: &'a Shared,
    state: MutexGuard<'a, WorkerState>,
    timeout: Duration,
) -> MutexGuard<'a, WorkerState> {
    match shared.wake.wait_timeout(state, timeout) {
        Ok((state, _)) => state,
        Err(poisoned) => poisoned.into_inner().0,
    }
}

pub(super) fn mark_lane_stopped(state: &mut WorkerState, lane: Lane) {
    // Clearing the queue drops each job's reply sender, which fails the caller's `recv()`.
    match lane {
        Lane::Generation => {
            state.generation_lane_alive = false;
            state.llm_jobs.clear();
            state.current_llm_job = None;
        }
        Lane::Embedding => {
            state.embedding_lane_alive = false;
            state.query_jobs.clear();
            state.current_embedding_job = None;
        }
    }
}

pub(super) struct LaneExitGuard {
    pub(super) shared: Arc<Shared>,
    pub(super) lane: Lane,
}

impl Drop for LaneExitGuard {
    fn drop(&mut self) {
        let mut state = lock_worker_state(&self.shared);
        mark_lane_stopped(&mut state, self.lane);
        let capacity = self.shared.timings.recent_failure_capacity;
        record_failure(
            &mut state,
            self.lane.thread_name().to_string(),
            self.lane.stopped_message(),
            capacity,
        );
        self.shared.wake.notify_all();
    }
}

pub(super) fn record_failure(
    state: &mut WorkerState,
    job_label: String,
    message: String,
    capacity: usize,
) {
    state.recent_failures.push_front(LocalAiFailure {
        occurred_at: Utc::now(),
        job: job_label,
        message,
    });
    state.recent_failures.truncate(capacity);
}

/// Returns the job result and whether it panicked (the runner's model may then be inconsistent).
fn run_job_catching_panics<T>(
    job: impl FnOnce() -> Result<T, String>,
) -> (Result<T, String>, bool) {
    match catch_unwind(AssertUnwindSafe(job)) {
        Ok(result) => (result, false),
        Err(payload) => {
            let detail = payload
                .downcast_ref::<&str>()
                .map(|text| text.to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_string());
            (Err(format!("local AI job panicked: {detail}")), true)
        }
    }
}

/// How long until an idle loaded model should be unloaded; `Some(ZERO)` means unload now.
fn time_until_idle_unload(
    model_loaded: bool,
    since_last_job: Duration,
    idle_unload_after: Duration,
) -> Option<Duration> {
    model_loaded.then(|| idle_unload_after.saturating_sub(since_last_job))
}

/// Runs on the generation lane thread. The runner is built here, after the exit guard exists, so a
/// panicking factory also marks the lane dead instead of leaving callers blocked on `recv()`.
pub(super) fn generation_lane_loop<Runner: LlmLaneRunner>(
    shared: Arc<Shared>,
    make_runner: impl FnOnce() -> Runner,
) {
    let _exit_guard = LaneExitGuard {
        shared: Arc::clone(&shared),
        lane: Lane::Generation,
    };
    let mut runner = make_runner();
    let mut last_job_finished = Instant::now();
    loop {
        let job = {
            let mut state = lock_worker_state(&shared);
            loop {
                if let Some(job) = state.llm_jobs.pop_front() {
                    state.current_llm_job = Some(format!("llm:{}", job.task.as_str()));
                    break job;
                }
                if std::mem::take(&mut state.generation_unload_requested)
                    && runner.has_loaded_model()
                {
                    drop(state);
                    runner.unload_model();
                    tracing::info!("local AI: generation model unloaded on request");
                    state = lock_worker_state(&shared);
                    continue;
                }
                let idle_unload_after = Duration::from_secs(state.policy.model_idle_unload_seconds);
                let idle_wait = time_until_idle_unload(
                    runner.has_loaded_model(),
                    last_job_finished.elapsed(),
                    idle_unload_after,
                );
                if idle_wait == Some(Duration::ZERO) {
                    // Freeing model weights can take a while; status polls and submissions must
                    // not wait on it. The runner belongs to this lane, not to the shared state.
                    drop(state);
                    runner.unload_model();
                    state = lock_worker_state(&shared);
                    continue;
                }
                let wait = idle_wait
                    .unwrap_or(shared.timings.maximum_idle_poll_interval)
                    .min(shared.timings.maximum_idle_poll_interval);
                state = wait_for_wake(&shared, state, wait);
            }
        };

        let label = format!("llm:{}", job.task.as_str());
        let _ = job.started_running_at.set(Instant::now());
        // A job cancelled while queued is skipped; a cancel or timeout is the user's choice, not
        // a lane failure, so neither is recorded as one.
        let (result, panicked) = if job.cancellation().is_cancelled() {
            (Err(LLM_GENERATION_CANCELLED_MESSAGE.to_string()), false)
        } else {
            run_job_catching_panics(|| runner.run_llm(&job))
        };
        if panicked {
            runner.unload_model();
        }
        let error = result
            .as_ref()
            .err()
            .filter(|_| !job.cancellation().is_cancelled())
            .cloned();
        let _ = job.response.send(result);
        last_job_finished = Instant::now();
        let mut state = lock_worker_state(&shared);
        state.current_llm_job = None;
        if let Some(message) = error {
            let capacity = shared.timings.recent_failure_capacity;
            record_failure(&mut state, label, message, capacity);
        }
        // Wakes the embedding lane, whose note jobs yield to generation.
        shared.wake.notify_all();
    }
}

/// Runs the app's listener outside the worker state lock, so it may take other locks (derived
/// caches) or emit events without blocking the lanes or status polls.
fn announce_note_embedded(shared: &Shared, job: &NoteJob) {
    let listener = shared
        .note_embedded_listener
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(listener) = listener {
        let event = NoteEmbeddedEvent {
            book_root: job.book_root.clone(),
            note_id: job.note_id.clone(),
        };
        // A panicking listener must not take the embedding lane down with it.
        if catch_unwind(AssertUnwindSafe(|| listener(&event))).is_err() {
            tracing::error!(note_id = %syllepsis_core::log_redaction::loggable(&job.note_id), "note-embedded listener panicked");
        }
    }
}

enum EmbeddingLaneJob {
    Query(QueryJob),
    Note(NoteJob),
}

/// Whether background note jobs may run now: no model block, no generation queued or running, no
/// pending free-memory retry, and the policy, profile and device conditions allow them.
fn note_jobs_runnable(shared: &Shared, state: &WorkerState, conditions: &DeviceConditions) -> bool {
    if state.note_block_reason.is_some()
        || state.current_llm_job.is_some()
        || !state.llm_jobs.is_empty()
        || waiting_for_free_memory(state)
    {
        return false;
    }
    policy_note_block_reason(shared, state, conditions).is_none()
}

/// Before a load (no model resident), whether the device has the free memory the profile asks
/// for. Read fresh, outside the state lock: on Android it crosses JNI.
fn has_room_to_load_model<Runner: EmbeddingLaneRunner>(shared: &Shared, runner: &Runner) -> bool {
    if runner.has_loaded_model() || shared.profile.min_available_memory_mb_before_load.is_none() {
        return true;
    }
    let available_memory_mb = shared.conditions.fresh().available_memory_mb;
    let has_room = shared.profile.has_room_to_load(available_memory_mb);
    if !has_room {
        tracing::info!(
            available_memory_mb,
            required_mb = shared.profile.min_available_memory_mb_before_load,
            "local AI: embedding model load deferred for lack of free memory"
        );
    }
    has_room
}

/// Shown to a search whose query could not be embedded; search then ranks lexically.
const QUERY_DEFERRED_LOW_MEMORY_MESSAGE: &str =
    "not enough free memory to load the embedding model; search uses text matching only";

/// Put a note job back to retry after the low-memory delay. A newer job queued for the same note
/// meanwhile wins: it holds the later content.
fn defer_note_job_for_memory(shared: &Shared, mut job: NoteJob) {
    let retry_at = Instant::now() + shared.timings.low_memory_load_retry_delay;
    job.due_at = retry_at;
    let mut state = lock_worker_state(shared);
    state.memory_deferral_until = Some(retry_at);
    state.current_embedding_job = None;
    state
        .note_jobs
        .entry(note_job_key(&job.book_root, &job.note_id))
        .or_insert(job);
}

/// The embedding lane's sleep when it has nothing to run. Blocked note jobs (even overdue ones)
/// never shorten it: they wait for a condvar notify or the bounded poll, never a zero timeout.
pub(super) fn embedding_lane_wait(
    note_jobs: &HashMap<String, NoteJob>,
    note_jobs_are_runnable: bool,
    idle_unload_wait: Option<Duration>,
    maximum_idle_poll_interval: Duration,
) -> Duration {
    let now = Instant::now();
    let next_note_due = note_jobs_are_runnable
        .then(|| {
            note_jobs
                .values()
                .map(|job| job.due_at.saturating_duration_since(now))
                .min()
        })
        .flatten();
    [next_note_due, idle_unload_wait]
        .into_iter()
        .flatten()
        .fold(maximum_idle_poll_interval, Duration::min)
}

fn next_ready_note_job(jobs: &HashMap<String, NoteJob>) -> Option<String> {
    let now = Instant::now();
    jobs.iter()
        .filter(|(_, job)| job.due_at <= now)
        .min_by_key(|(_, job)| job.due_at)
        .map(|(key, _)| key.clone())
}

/// Runs on the embedding lane thread; builds its runner after the exit guard, as the generation
/// lane does.
pub(super) fn embedding_lane_loop<Runner: EmbeddingLaneRunner>(
    shared: Arc<Shared>,
    make_runner: impl FnOnce() -> Runner,
) {
    let _exit_guard = LaneExitGuard {
        shared: Arc::clone(&shared),
        lane: Lane::Embedding,
    };
    let mut runner = make_runner();
    let mut last_job_finished = Instant::now();
    let mut last_job_was_query = false;
    loop {
        // Read with the state lock released (see `policy_note_block_reason`).
        let mut conditions = shared.conditions.current();
        let job = {
            let mut state = lock_worker_state(&shared);
            loop {
                // Before any queued query, so none is answered from text cached before a lock.
                if std::mem::take(&mut state.query_embedding_cache_clear_requested) {
                    runner.clear_query_embedding_cache();
                }
                if let Some(job) = state.query_jobs.pop_front() {
                    state.current_embedding_job = Some("embedding:search-query".into());
                    break EmbeddingLaneJob::Query(job);
                }
                if std::mem::take(&mut state.embedding_unload_requested)
                    && runner.has_loaded_model()
                {
                    drop(state);
                    runner.unload_model();
                    tracing::info!("local AI: embedding model unloaded on request");
                    state = lock_worker_state(&shared);
                    state.embedding_model_loaded = false;
                    continue;
                }
                let runnable = note_jobs_runnable(&shared, &state, &conditions);
                if runnable {
                    if let Some(key) = next_ready_note_job(&state.note_jobs) {
                        let job = state.note_jobs.remove(&key).expect("key was just found");
                        state.current_embedding_job =
                            Some(format!("embedding:note:{}", job.note_id));
                        break EmbeddingLaneJob::Note(job);
                    }
                }
                let idle_unload_after =
                    Duration::from_secs(shared.profile.effective_idle_unload_seconds(
                        state.policy.model_idle_unload_seconds,
                        last_job_was_query,
                    ));
                let idle_wait = time_until_idle_unload(
                    runner.has_loaded_model(),
                    last_job_finished.elapsed(),
                    idle_unload_after,
                );
                if idle_wait == Some(Duration::ZERO) {
                    // Freeing model weights can take a while; status polls and submissions must
                    // not wait on it. The runner belongs to this lane, not to the shared state.
                    drop(state);
                    runner.unload_model();
                    state = lock_worker_state(&shared);
                    state.embedding_model_loaded = false;
                    continue;
                }
                let wait = embedding_lane_wait(
                    &state.note_jobs,
                    runnable,
                    idle_wait,
                    shared.timings.maximum_idle_poll_interval,
                );
                drop(wait_for_wake(&shared, state, wait));
                conditions = shared.conditions.current();
                state = lock_worker_state(&shared);
            }
        };

        if !has_room_to_load_model(&shared, &runner) {
            match job {
                EmbeddingLaneJob::Query(job) => {
                    let _ = job
                        .response
                        .send(Err(QUERY_DEFERRED_LOW_MEMORY_MESSAGE.to_string()));
                    lock_worker_state(&shared).current_embedding_job = None;
                }
                EmbeddingLaneJob::Note(job) => defer_note_job_for_memory(&shared, job),
            }
            shared.wake.notify_all();
            continue;
        }
        last_job_was_query = matches!(job, EmbeddingLaneJob::Query(_));
        let (label, error) = match job {
            EmbeddingLaneJob::Query(job) => {
                let label = "embedding:search-query".to_string();
                let (result, panicked) = run_job_catching_panics(|| runner.embed_query(&job));
                if panicked {
                    runner.unload_model();
                }
                let error = result.as_ref().err().cloned();
                let _ = job.response.send(result);
                // Opening Search on a device with no embedder downloaded is normal, not a failure:
                // only a search the user asked for reports the missing model.
                let is_warm_up = matches!(job.purpose, QueryJobPurpose::WarmUpEmbedder);
                let error = error.filter(|message| !(is_warm_up && model_unavailable(message)));
                (label, error)
            }
            EmbeddingLaneJob::Note(job) => {
                let label = format!("embedding:note:{}", job.note_id);
                let (result, panicked) = run_job_catching_panics(|| runner.embed_note(&job));
                if panicked {
                    runner.unload_model();
                }
                if result == Ok(NoteEmbedOutcome::Embedded) {
                    announce_note_embedded(&shared, &job);
                }
                let error = result.err();
                if error.as_deref().is_some_and(model_unavailable) {
                    let key = note_job_key(&job.book_root, &job.note_id);
                    let mut state = lock_worker_state(&shared);
                    state.blocked_note_jobs.insert(key, job);
                    state.note_block_reason = error;
                    (label, None)
                } else {
                    (label, error)
                }
            }
        };
        last_job_finished = Instant::now();
        let mut state = lock_worker_state(&shared);
        state.current_embedding_job = None;
        state.embedding_model_loaded = runner.has_loaded_model();
        if state.embedding_model_loaded {
            // The model is resident, so no load is pending a memory retry.
            state.memory_deferral_until = None;
        }
        if let Some(message) = error {
            let capacity = shared.timings.recent_failure_capacity;
            record_failure(&mut state, label, message, capacity);
        }
        shared.wake.notify_all();
    }
}
