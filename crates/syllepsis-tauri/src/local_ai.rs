//! Session-scoped queues for every in-process model call, served by two lanes (see `lanes`).

mod device_policy;
mod lanes;
mod power;
mod runners;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_device_policy;
#[cfg(test)]
mod tests_lane_lifecycle;
#[cfg(test)]
mod tests_lanes;
mod worker_config;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Serialize;
use syllepsis_core::config::ModelRef;
use syllepsis_core::embeddings::{stale_or_missing_note_ids, Embedding};
use syllepsis_core::id::NoteId;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal};
use syllepsis_core::model::Note;
use syllepsis_core::storage::{Book, NoteStore};

use device_policy::{read_device_policy_file, write_device_policy_file};
pub use device_policy::{
    LocalAiDevicePolicy, MODEL_IDLE_UNLOAD_SECONDS_RANGE, NOTE_EMBEDDING_DEBOUNCE_SECONDS_RANGE,
};
use lanes::{
    embedding_lane_loop, generation_lane_loop, lock_worker_state, mark_lane_stopped,
    record_failure, Lane,
};
pub use power::PowerSource;
use power::PowerSourceCache;
use runners::{EmbeddingLaneRunner, LlmLaneRunner, OnnxEmbeddingRunner, OnnxLlmRunner};
pub use worker_config::LocalAiWorkerTimings;

#[derive(Debug, Clone, Serialize)]
pub struct LocalAiFailure {
    pub occurred_at: chrono::DateTime<Utc>,
    pub job: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalAiWorkerStatus {
    pub current_job: Option<String>,
    pub pending_llm_jobs: usize,
    pub pending_query_jobs: usize,
    pub pending_note_jobs: usize,
    pub blocked_note_jobs: usize,
    pub note_block_reason: Option<String>,
    pub power_source: PowerSource,
    pub policy: LocalAiDevicePolicy,
    pub recent_failures: Vec<LocalAiFailure>,
}

/// What an LLM job runs over: a note stored in the book (loaded from disk by id when the job
/// executes) or a transient note carried inline (import chunks that are not stored notes).
enum LlmJobPayload {
    Stored(String),
    Inline(Box<Note>),
}

struct LlmJob {
    book_root: PathBuf,
    models_root: PathBuf,
    payload: LlmJobPayload,
    task: LlmTask,
    model_override: Option<ModelRef>,
    options: LlmTaskOptions,
    response: mpsc::SyncSender<Result<Proposal, String>>,
}

struct QueryJob {
    book_root: PathBuf,
    models_root: PathBuf,
    query: String,
    response: mpsc::SyncSender<Result<Embedding, String>>,
}

#[derive(Clone)]
struct NoteJob {
    book_root: PathBuf,
    models_root: PathBuf,
    note_id: String,
    due_at: Instant,
}

struct WorkerState {
    llm_jobs: VecDeque<LlmJob>,
    query_jobs: VecDeque<QueryJob>,
    note_jobs: HashMap<String, NoteJob>,
    blocked_note_jobs: HashMap<String, NoteJob>,
    note_block_reason: Option<String>,
    current_llm_job: Option<String>,
    current_embedding_job: Option<String>,
    generation_lane_alive: bool,
    embedding_lane_alive: bool,
    policy: LocalAiDevicePolicy,
    preferences_path: Option<PathBuf>,
    recent_failures: VecDeque<LocalAiFailure>,
}

struct Shared {
    state: Mutex<WorkerState>,
    /// One condvar for both lanes: every state change calls `notify_all`.
    wake: Condvar,
    timings: LocalAiWorkerTimings,
    power: PowerSourceCache,
}

#[derive(Clone)]
pub struct LocalAiWorker {
    shared: Arc<Shared>,
}

impl LocalAiWorker {
    pub fn new() -> LocalAiWorker {
        Self::with_runners(
            OnnxLlmRunner::default,
            OnnxEmbeddingRunner::default,
            LocalAiWorkerTimings::default(),
        )
    }

    /// Runners are built on their lane thread because loaded ONNX models are not `Send`.
    fn with_runners<GenerationRunner, EmbeddingRunner>(
        make_llm_runner: impl FnOnce() -> GenerationRunner + Send + 'static,
        make_embedding_runner: impl FnOnce() -> EmbeddingRunner + Send + 'static,
        timings: LocalAiWorkerTimings,
    ) -> LocalAiWorker
    where
        GenerationRunner: LlmLaneRunner,
        EmbeddingRunner: EmbeddingLaneRunner,
    {
        let shared = Arc::new(Shared {
            state: Mutex::new(WorkerState {
                llm_jobs: VecDeque::new(),
                query_jobs: VecDeque::new(),
                note_jobs: HashMap::new(),
                blocked_note_jobs: HashMap::new(),
                note_block_reason: None,
                current_llm_job: None,
                current_embedding_job: None,
                generation_lane_alive: true,
                embedding_lane_alive: true,
                policy: LocalAiDevicePolicy::default(),
                preferences_path: None,
                recent_failures: VecDeque::new(),
            }),
            wake: Condvar::new(),
            power: PowerSourceCache::new(timings.power_source_cache_lifetime),
            timings,
        });
        let generation_shared = Arc::clone(&shared);
        spawn_lane(&shared, Lane::Generation, move || {
            generation_lane_loop(generation_shared, make_llm_runner)
        });
        let embedding_shared = Arc::clone(&shared);
        spawn_lane(&shared, Lane::Embedding, move || {
            embedding_lane_loop(embedding_shared, make_embedding_runner)
        });
        LocalAiWorker { shared }
    }

    /// Load the device policy stored at `path`. A missing file keeps the defaults; an unreadable,
    /// unparseable or out-of-range file also keeps the defaults but is recorded as a visible
    /// failure and left on disk untouched for the user to fix.
    pub fn configure_preferences_path(&self, path: PathBuf) {
        let loaded = read_device_policy_file(&path);
        let mut state = lock_worker_state(&self.shared);
        state.preferences_path = Some(path);
        match loaded {
            Ok(stored_policy) => state.policy = stored_policy.unwrap_or_default(),
            Err(message) => {
                tracing::error!(error = %message, "local AI device preferences ignored");
                state.policy = LocalAiDevicePolicy::default();
                let capacity = self.shared.timings.recent_failure_capacity;
                record_failure(
                    &mut state,
                    "local-ai:device-preferences".into(),
                    format!("device preferences ignored, defaults in use: {message}"),
                    capacity,
                );
            }
        }
        self.shared.wake.notify_all();
    }

    pub fn policy(&self) -> LocalAiDevicePolicy {
        lock_worker_state(&self.shared).policy.clone()
    }

    /// Validate, persist, then apply. The live policy changes only after the preferences write
    /// succeeded, so a failed save never leaves workers running a policy Settings reported as
    /// rejected.
    pub fn update_policy(
        &self,
        policy: LocalAiDevicePolicy,
    ) -> Result<LocalAiDevicePolicy, String> {
        policy.validate()?;
        // The state lock is held across the write so two concurrent updates cannot leave the
        // file and the live policy describing different saves.
        let mut state = lock_worker_state(&self.shared);
        if let Some(path) = &state.preferences_path {
            write_device_policy_file(path, &policy)?;
        }
        state.policy = policy.clone();
        drop(state);
        self.shared.wake.notify_all();
        Ok(policy)
    }

    pub fn enqueue_note(&self, book: &Book, note_id: String, expedite: bool) -> Result<(), String> {
        // PIN-locked notes never get automatic embedding/summary jobs — this is a defense-in-depth
        // guard here (not just at the `update_note` call site) so every current and future caller
        // is covered: no plaintext-derived artifact should be generated from content the session
        // may not even currently be able to see (privacy-security.md "PIN-Locked Notes").
        if let Ok(id) = NoteId::parse(&note_id) {
            if book
                .store
                .read_note(&id)
                .map(|note| note.is_pin_locked())
                .unwrap_or(false)
            {
                return Ok(());
            }
        }
        let models_root = book
            .models_root()
            .ok_or_else(|| "local model directory unavailable".to_string())?
            .to_path_buf();
        let mut state = lock_worker_state(&self.shared);
        let delay = if expedite {
            Duration::ZERO
        } else {
            Duration::from_secs(state.policy.note_embedding_debounce_seconds)
        };
        let key = note_job_key(&book.root, &note_id);
        state.note_jobs.insert(
            key.clone(),
            NoteJob {
                book_root: book.root.clone(),
                models_root,
                note_id,
                due_at: Instant::now() + delay,
            },
        );
        state.blocked_note_jobs.remove(&key);
        state.note_block_reason = None;
        self.shared.wake.notify_all();
        Ok(())
    }

    pub fn enqueue_note_path(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        note_id: String,
        expedite: bool,
    ) {
        let mut state = lock_worker_state(&self.shared);
        let delay = if expedite {
            Duration::ZERO
        } else {
            Duration::from_secs(state.policy.note_embedding_debounce_seconds)
        };
        let key = note_job_key(&book_root, &note_id);
        state.note_jobs.insert(
            key.clone(),
            NoteJob {
                book_root,
                models_root,
                note_id,
                due_at: Instant::now() + delay,
            },
        );
        state.blocked_note_jobs.remove(&key);
        state.note_block_reason = None;
        self.shared.wake.notify_all();
    }

    pub fn enqueue_all_stale(&self, book: &Book, expedite: bool) -> Result<usize, String> {
        let notes = book
            .store
            .read_all_notes()
            .map_err(|error| error.to_string())?;
        let ids = stale_or_missing_note_ids(book, &notes).map_err(|error| error.to_string())?;
        lock_worker_state(&self.shared).note_block_reason = None;
        for id in &ids {
            self.enqueue_note(book, id.clone(), expedite)?;
        }
        Ok(ids.len())
    }

    pub fn submit_query(&self, book: &Book, query: String) -> Result<Embedding, String> {
        let models_root = book
            .models_root()
            .ok_or_else(|| "local model directory unavailable".to_string())?
            .to_path_buf();
        self.submit_query_for_roots(book.root.clone(), models_root, query)
    }

    /// [`Self::submit_query`] without a `&Book`, so a caller can release the book mutex while
    /// the query waits behind other local-AI work.
    pub fn submit_query_for_roots(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        query: String,
    ) -> Result<Embedding, String> {
        let (response_tx, response_rx) = mpsc::sync_channel(1);
        {
            let mut state = lock_worker_state(&self.shared);
            if !state.embedding_lane_alive {
                return Err(Lane::Embedding.stopped_message());
            }
            state.query_jobs.push_back(QueryJob {
                book_root,
                models_root,
                query,
                response: response_tx,
            });
        }
        self.shared.wake.notify_all();
        // A dead lane drops the queued sender, so this returns Err rather than blocking.
        response_rx
            .recv()
            .map_err(|_| Lane::Embedding.stopped_message())?
    }

    /// Takes paths, not `&Book`, so callers release the book lock before blocking on a generation
    /// that can take minutes; the generation lane opens the book itself.
    pub fn submit_llm_path(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        note_id: String,
        task: LlmTask,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
    ) -> Result<Proposal, String> {
        self.submit_llm_job(
            book_root,
            models_root,
            LlmJobPayload::Stored(note_id),
            task,
            model_override,
            options,
        )
    }

    /// Run an LLM task over a transient note that is not stored in the book (import chunks).
    pub fn submit_llm_inline_path(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        note: Note,
        task: LlmTask,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
    ) -> Result<Proposal, String> {
        self.submit_llm_job(
            book_root,
            models_root,
            LlmJobPayload::Inline(Box::new(note)),
            task,
            model_override,
            options,
        )
    }

    fn submit_llm_job(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
        payload: LlmJobPayload,
        task: LlmTask,
        model_override: Option<ModelRef>,
        options: LlmTaskOptions,
    ) -> Result<Proposal, String> {
        let (response_tx, response_rx) = mpsc::sync_channel(1);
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
                response: response_tx,
            });
        }
        self.shared.wake.notify_all();
        response_rx
            .recv()
            .map_err(|_| Lane::Generation.stopped_message())?
    }

    pub fn status(&self) -> LocalAiWorkerStatus {
        let power_source = self.shared.power.current();
        let state = lock_worker_state(&self.shared);
        let policy_blocked = note_generation_blocked(&state.policy, &power_source);
        let model_blocked = state.note_block_reason.is_some();
        let pending_note_jobs = state.note_jobs.len() + state.blocked_note_jobs.len();
        LocalAiWorkerStatus {
            // Generation is what the user asked for, so it is the job worth showing.
            current_job: state
                .current_llm_job
                .clone()
                .or_else(|| state.current_embedding_job.clone()),
            pending_llm_jobs: state.llm_jobs.len(),
            pending_query_jobs: state.query_jobs.len(),
            pending_note_jobs,
            blocked_note_jobs: if policy_blocked || model_blocked {
                pending_note_jobs
            } else {
                state.blocked_note_jobs.len()
            },
            note_block_reason: state.note_block_reason.clone().or_else(|| {
                policy_blocked.then(|| note_generation_block_reason(&state.policy, &power_source))
            }),
            power_source,
            policy: state.policy.clone(),
            recent_failures: state.recent_failures.iter().cloned().collect(),
        }
    }
}

impl Default for LocalAiWorker {
    fn default() -> Self {
        Self::new()
    }
}

fn spawn_lane(shared: &Arc<Shared>, lane: Lane, lane_loop: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new()
        .name(lane.thread_name().into())
        .spawn(lane_loop)
    {
        tracing::error!(error = %error, lane = lane.thread_name(), "local AI lane failed to start");
        mark_lane_stopped(&mut lock_worker_state(shared), lane);
    }
}

fn note_job_key(book_root: &Path, note_id: &str) -> String {
    format!("{}\n{note_id}", book_root.display())
}

fn note_generation_blocked(policy: &LocalAiDevicePolicy, power: &PowerSource) -> bool {
    !policy.generate_note_embeddings
        || (policy.pause_note_embeddings_on_battery && *power == PowerSource::Battery)
}

fn note_generation_block_reason(policy: &LocalAiDevicePolicy, power: &PowerSource) -> String {
    if !policy.generate_note_embeddings {
        return "Note embedding generation is disabled on this device".into();
    }
    if policy.pause_note_embeddings_on_battery && *power == PowerSource::Battery {
        return "Note embedding generation is paused while on battery".into();
    }
    "Note embedding generation is paused".into()
}

fn model_unavailable(message: &str) -> bool {
    message.contains("not downloaded")
        || message.contains("local model directory unavailable")
        || message.contains("does not include local ONNX")
}
