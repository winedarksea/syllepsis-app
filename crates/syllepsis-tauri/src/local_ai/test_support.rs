//! Test-only `LocalAiWorker` helpers: an ungated enqueue for lane tests and queue inspection for
//! tests elsewhere in the crate (the file watcher's gating).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use super::device_conditions::{DeviceConditions, DeviceConditionsSource, PowerSource};
use super::lanes::lock_worker_state;
use super::runners::{EmbeddingLaneRunner, LlmLaneRunner};
use super::{
    note_job_key, EmbeddingRuntimeProfile, LocalAiWorker, LocalAiWorkerTimings, NoteJob,
    WorkerSetup,
};

/// Conditions a test can change while the worker runs (pair with a zero cache lifetime).
pub(super) struct SwitchableConditions(pub(super) Mutex<DeviceConditions>);

impl SwitchableConditions {
    pub(super) fn new(conditions: DeviceConditions) -> Arc<SwitchableConditions> {
        Arc::new(SwitchableConditions(Mutex::new(conditions)))
    }

    pub(super) fn set(&self, conditions: DeviceConditions) {
        *self.0.lock().unwrap() = conditions;
    }
}

impl DeviceConditionsSource for SwitchableConditions {
    fn read(&self) -> DeviceConditions {
        self.0.lock().unwrap().clone()
    }
}

/// The default test device: on AC with plenty of free memory, so no gate fires unless a test
/// sets one up.
pub(super) struct PluggedInWithFreeMemory;

/// Free memory reported by [`PluggedInWithFreeMemory`].
const TEST_DEVICE_FREE_MEMORY_MB: u64 = 64 * 1024;

impl DeviceConditionsSource for PluggedInWithFreeMemory {
    fn read(&self) -> DeviceConditions {
        DeviceConditions {
            power_source: PowerSource::Ac,
            available_memory_mb: Some(TEST_DEVICE_FREE_MEMORY_MB),
            ..DeviceConditions::unknown()
        }
    }
}

impl LocalAiWorker {
    /// A worker on a device with `profile`, reading `conditions_source`.
    pub(super) fn with_runners_on_device<GenerationRunner, EmbeddingRunner>(
        make_llm_runner: impl FnOnce() -> GenerationRunner + Send + 'static,
        make_embedding_runner: impl FnOnce() -> EmbeddingRunner + Send + 'static,
        timings: LocalAiWorkerTimings,
        profile: EmbeddingRuntimeProfile,
        conditions_source: Arc<dyn DeviceConditionsSource>,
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
                profile,
                conditions_source,
            },
        )
    }

    /// Ungated enqueue by path, for lane tests that have no book.
    pub(super) fn enqueue_note_path(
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

    /// Ids of queued note jobs (runnable or blocked), sorted. For tests outside this module.
    pub(crate) fn pending_note_job_ids(&self) -> Vec<String> {
        let state = lock_worker_state(&self.shared);
        let mut ids: Vec<String> = state
            .note_jobs
            .values()
            .chain(state.blocked_note_jobs.values())
            .map(|job| job.note_id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Seconds until the queued job for `note_id` is due, rounded up. For tests.
    pub(crate) fn pending_note_job_delay_seconds(&self, note_id: &str) -> Option<u64> {
        let state = lock_worker_state(&self.shared);
        let now = Instant::now();
        state
            .note_jobs
            .values()
            .find(|job| job.note_id == note_id)
            .map(|job| {
                job.due_at
                    .saturating_duration_since(now)
                    .as_secs_f64()
                    .ceil() as u64
            })
    }
}
