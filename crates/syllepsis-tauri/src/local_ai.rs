//! Session-scoped queues for every in-process model call, served by two lanes (see `lanes`).

mod device_conditions;
mod device_controls;
mod device_policy;
mod lanes;
mod llm_submission;
mod note_gate;
mod query_embedding_cache;
mod query_warm_up;
mod runners;
mod runtime_profile;
mod status;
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
#[cfg(test)]
mod tests_runtime_profile;
mod worker_book_cache;
mod worker_config;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use syllepsis_core::embeddings::{note_embedding_is_stale_in, Embedding};
use syllepsis_core::id::NoteId;
use syllepsis_core::search::CategoryPrivacyFlags;
use syllepsis_core::storage::{layout, Book, NoteStore};

use device_conditions::DeviceConditionsCache;
pub use device_conditions::{
    DesktopDeviceConditionsSource, DeviceConditions, DeviceConditionsSource, PowerSource,
};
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
use query_warm_up::QueryJobPurpose;
use runners::{EmbeddingLaneRunner, LlmLaneRunner, OnnxEmbeddingRunner, OnnxLlmRunner};
pub use runtime_profile::EmbeddingRuntimeProfile;
pub use status::{LocalAiFailure, LocalAiWorkerStatus};
pub use worker_config::LocalAiWorkerTimings;

struct QueryJob {
    book_root: PathBuf,
    models_root: PathBuf,
    purpose: QueryJobPurpose,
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
    /// False while the app is in the background (Android `onStop`); see
    /// `EmbeddingRuntimeProfile::pause_while_app_hidden`.
    app_visible: bool,
    /// Set by the embedding lane after each job and unload, for the status view.
    embedding_model_loaded: bool,
    /// Control messages: each lane drops its loaded model at its next chance (memory pressure,
    /// app hidden). Flags, not a channel, because the lanes already sleep on the state condvar.
    generation_unload_requested: bool,
    embedding_unload_requested: bool,
    /// The embedding lane forgets its cached query embeddings at its next chance (lock, book
    /// close, memory trim): they are user plaintext.
    query_embedding_cache_clear_requested: bool,
    /// Note jobs wait until then after a load was deferred for lack of free memory.
    memory_deferral_until: Option<Instant>,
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
    conditions: DeviceConditionsCache,
    /// Fixed for the process: total RAM does not change while the app runs.
    profile: EmbeddingRuntimeProfile,
    /// Bumped when the book changed wholesale (sync pass, external category/config edit) so each
    /// lane reopens its cached `Book` (see `worker_book_cache`). Shared with the lane runners.
    worker_book_generation: Arc<AtomicU64>,
    note_embedded_listener: Mutex<Option<NoteEmbeddedListener>>,
}

/// What the lanes share besides the queues; tests pass their own.
struct WorkerSetup {
    timings: LocalAiWorkerTimings,
    worker_book_generation: Arc<AtomicU64>,
    profile: EmbeddingRuntimeProfile,
    conditions_source: Arc<dyn DeviceConditionsSource>,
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
        let profile = EmbeddingRuntimeProfile::for_this_device();
        let capability = profile.capability();
        let timings = LocalAiWorkerTimings::default();
        let query_embedding_cache_capacity = timings.query_embedding_cache_capacity;
        Self::with_runners_sharing_book_generation(
            move || OnnxLlmRunner::new(llm_book_generation),
            move || {
                OnnxEmbeddingRunner::new(
                    embedding_book_generation,
                    capability,
                    query_embedding_cache_capacity,
                )
            },
            WorkerSetup {
                timings,
                worker_book_generation,
                profile,
                conditions_source: Arc::new(DesktopDeviceConditionsSource),
            },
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
            WorkerSetup {
                timings,
                worker_book_generation: Arc::new(AtomicU64::new(0)),
                profile: EmbeddingRuntimeProfile::for_tier(
                    syllepsis_core::onnx::DeviceMemoryTier::Full,
                    false,
                ),
                conditions_source: Arc::new(test_support::PluggedInWithFreeMemory),
            },
        )
    }

    /// Runners are built on their lane thread because loaded ONNX models are not `Send`.
    fn with_runners_sharing_book_generation<GenerationRunner, EmbeddingRunner>(
        make_llm_runner: impl FnOnce() -> GenerationRunner + Send + 'static,
        make_embedding_runner: impl FnOnce() -> EmbeddingRunner + Send + 'static,
        setup: WorkerSetup,
    ) -> LocalAiWorker
    where
        GenerationRunner: LlmLaneRunner,
        EmbeddingRunner: EmbeddingLaneRunner,
    {
        let WorkerSetup {
            timings,
            worker_book_generation,
            profile,
            conditions_source,
        } = setup;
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
                app_visible: true,
                embedding_model_loaded: false,
                generation_unload_requested: false,
                embedding_unload_requested: false,
                query_embedding_cache_clear_requested: false,
                memory_deferral_until: None,
            }),
            wake: Condvar::new(),
            conditions: DeviceConditionsCache::new(
                timings.device_conditions_cache_lifetime,
                conditions_source,
            ),
            profile,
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
        let freshness = self.freshness_context(book);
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
                purpose: QueryJobPurpose::Embed(query),
                response: response_tx,
            });
        }
        self.shared.wake.notify_all();
        // A dead lane drops the queued sender, so this returns Err rather than blocking.
        response_rx
            .recv()
            .map_err(|_| Lane::Embedding.stopped_message())?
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

fn model_unavailable(message: &str) -> bool {
    message.contains("not downloaded")
        || message.contains("local model directory unavailable")
        || message.contains("does not include local ONNX")
}
