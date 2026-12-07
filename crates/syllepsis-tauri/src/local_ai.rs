//! Session-scoped queues for every in-process model call, served by two lanes (see `lanes`).

mod device_policy;
mod lanes;
mod llm_submission;
mod power;
mod runners;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_device_policy;
#[cfg(test)]
mod tests_lane_lifecycle;
#[cfg(test)]
mod tests_lanes;
#[cfg(test)]
mod tests_llm_cancel_timeout;
#[cfg(test)]
mod tests_note_enqueue;
mod worker_book_cache;
mod worker_config;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::Serialize;
use syllepsis_core::embeddings::{
    note_embedding_is_stale_in, Embedding, EmbeddingFreshnessContext,
};
use syllepsis_core::id::NoteId;
use syllepsis_core::search::CategoryPrivacyFlags;
use syllepsis_core::storage::{layout, Book, NoteStore};

use device_policy::{read_device_policy_file, write_device_policy_file};
pub use device_policy::{
    LocalAiDevicePolicy, FIRST_EMBEDDING_DEBOUNCE_SECONDS_RANGE, MODEL_IDLE_UNLOAD_SECONDS_RANGE,
    NOTE_EMBEDDING_DEBOUNCE_SECONDS_RANGE,
};
use lanes::{
    embedding_lane_loop, generation_lane_loop, lock_worker_state, mark_lane_stopped,
    record_failure, Lane,
};
use llm_submission::{LlmJob, LlmJobPayload};
pub use power::PowerSource;
use power::PowerSourceCache;
use runners::{EmbeddingLaneRunner, LlmLaneRunner, OnnxEmbeddingRunner, OnnxLlmRunner};
pub use worker_config::LocalAiWorkerTimings;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LocalAiFailure {
    pub occurred_at: chrono::DateTime<Utc>,
    pub job: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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

/// A note sidecar the embedding lane just wrote. Listeners invalidate derived caches and tell the
/// frontend, so capture-time views (related notes, overlap) refresh without polling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEmbeddedEvent {
    pub book_root: PathBuf,
    pub note_id: String,
}

type NoteEmbeddedListener = Arc<dyn Fn(&NoteEmbeddedEvent) + Send + Sync>;

struct Shared {
    state: Mutex<WorkerState>,
    /// One condvar for both lanes: every state change calls `notify_all`.
    wake: Condvar,
    timings: LocalAiWorkerTimings,
    power: PowerSourceCache,
    /// Bumped when the book changed wholesale (sync pass, external category/config edit) so each
    /// lane reopens its cached `Book` (see `worker_book_cache`). Shared with the lane runners.
    worker_book_generation: Arc<AtomicU64>,
    note_embedded_listener: Mutex<Option<NoteEmbeddedListener>>,
}

#[derive(Clone)]
pub struct LocalAiWorker {
    shared: Arc<Shared>,
}

impl LocalAiWorker {
    pub fn new() -> LocalAiWorker {
        let worker_book_generation = Arc::new(AtomicU64::new(0));
        let llm_book_generation = Arc::clone(&worker_book_generation);
        let embedding_book_generation = Arc::clone(&worker_book_generation);
        Self::with_runners_sharing_book_generation(
            move || OnnxLlmRunner::new(llm_book_generation),
            move || OnnxEmbeddingRunner::new(embedding_book_generation),
            LocalAiWorkerTimings::default(),
            worker_book_generation,
        )
    }

    #[cfg(test)]
    fn with_runners<GenerationRunner, EmbeddingRunner>(
        make_llm_runner: impl FnOnce() -> GenerationRunner + Send + 'static,
        make_embedding_runner: impl FnOnce() -> EmbeddingRunner + Send + 'static,
        timings: LocalAiWorkerTimings,
    ) -> LocalAiWorker
    where
        GenerationRunner: LlmLaneRunner,
        EmbeddingRunner: EmbeddingLaneRunner,
    {
        Self::with_runners_sharing_book_generation(
            make_llm_runner,
            make_embedding_runner,
            timings,
            Arc::new(AtomicU64::new(0)),
        )
    }

    /// Runners are built on their lane thread because loaded ONNX models are not `Send`.
    fn with_runners_sharing_book_generation<GenerationRunner, EmbeddingRunner>(
        make_llm_runner: impl FnOnce() -> GenerationRunner + Send + 'static,
        make_embedding_runner: impl FnOnce() -> EmbeddingRunner + Send + 'static,
        timings: LocalAiWorkerTimings,
        worker_book_generation: Arc<AtomicU64>,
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
            worker_book_generation,
            note_embedded_listener: Mutex::new(None),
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

    /// Make every lane reopen its cached `Book` before its next job. Call after anything that
    /// changes the book wholesale: a sync pass, or an external category or config edit.
    pub fn invalidate_cached_books(&self) {
        self.shared
            .worker_book_generation
            .fetch_add(1, Ordering::SeqCst);
    }

    /// Called on the embedding lane after each note sidecar it writes. One listener: the app sets
    /// it once at startup.
    pub fn set_note_embedded_listener(
        &self,
        listener: impl Fn(&NoteEmbeddedEvent) + Send + Sync + 'static,
    ) {
        *self
            .shared
            .note_embedded_listener
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(listener));
    }

    pub fn enqueue_note(&self, book: &Book, note_id: String, expedite: bool) -> Result<(), String> {
        // Notes whose embedding is gated (PIN-locked, excluded, or hidden or excluded by a
        // category) never get automatic jobs. This guard sits here, not only at call sites, so
        // every caller (saves, the file watcher, imports) is covered: no plaintext-derived
        // artifact may be generated for them (privacy-security.md "PIN-Locked Notes").
        let parsed_note_id = NoteId::parse(&note_id).map_err(|error| error.to_string())?;
        let Some(note) = book
            .store
            .read_note_if_exists(&parsed_note_id)
            .map_err(|error| error.to_string())?
        else {
            return Ok(());
        };
        let category_privacy =
            CategoryPrivacyFlags::for_book(book).map_err(|error| error.to_string())?;
        if !category_privacy.note_may_have_search_artifacts(&note) {
            return Ok(());
        }
        self.schedule_permitted_note_job(book, &parsed_note_id, expedite)
    }

    /// Queue (or re-time) the job for a note the caller has already checked may be embedded.
    fn schedule_permitted_note_job(
        &self,
        book: &Book,
        note_id: &NoteId,
        expedite: bool,
    ) -> Result<(), String> {
        if !syllepsis_core::onnx::ONNX_RUNTIME_COMPILED {
            return Ok(());
        }
        let has_any_embedding = layout::embedding_sidecar_path(&book.root, note_id).exists();
        let models_root = book
            .models_root()
            .ok_or_else(|| "local model directory unavailable".to_string())?
            .to_path_buf();
        let mut state = lock_worker_state(&self.shared);
        let delay = if expedite {
            Duration::ZERO
        } else if !has_any_embedding {
            Duration::from_secs(state.policy.first_embedding_debounce_seconds)
        } else {
            Duration::from_secs(state.policy.note_embedding_debounce_seconds)
        };
        let note_id = note_id.to_string();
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

    pub fn enqueue_all_stale(&self, book: &Book, expedite: bool) -> Result<usize, String> {
        self.enqueue_all_stale_until_stopped(book, expedite, &AtomicBool::new(false))
    }

    /// [`Self::enqueue_all_stale`] that gives up between notes once `stop_requested` is set, so
    /// a background sweep (the file watcher's) never holds up whoever is stopping it.
    pub fn enqueue_all_stale_until_stopped(
        &self,
        book: &Book,
        expedite: bool,
        stop_requested: &AtomicBool,
    ) -> Result<usize, String> {
        // Without a runtime (Android builds) every queued job could only fail, and the sweep
        // itself reads the whole book: skip it rather than pay for no work.
        if !syllepsis_core::onnx::ONNX_RUNTIME_COMPILED {
            return Ok(0);
        }
        let notes = book
            .store
            .read_all_notes()
            .map_err(|error| error.to_string())?;
        // Gated as `stale_or_missing_note_ids` is: locked, excluded or category-hidden notes are
        // never embedded, so they are never pending work.
        let category_privacy =
            CategoryPrivacyFlags::for_book(book).map_err(|error| error.to_string())?;
        let freshness = EmbeddingFreshnessContext::for_book(book);
        lock_worker_state(&self.shared).note_block_reason = None;
        let mut queued = 0;
        for note in &notes {
            if stop_requested.load(Ordering::SeqCst) {
                break;
            }
            if !category_privacy.note_may_have_search_artifacts(note)
                || !note_embedding_is_stale_in(book, note, &freshness)
                    .map_err(|error| error.to_string())?
            {
                continue;
            }
            self.schedule_permitted_note_job(book, &note.id, expedite)?;
            queued += 1;
        }
        Ok(queued)
    }

    /// Takes the book and models roots rather than a `&Book`, so a caller can release the book
    /// mutex while the query waits behind other local-AI work.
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
