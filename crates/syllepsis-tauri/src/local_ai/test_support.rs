//! Test-only `LocalAiWorker` helpers: an ungated enqueue for lane tests and queue inspection for
//! tests elsewhere in the crate (the file watcher's gating).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::lanes::lock_worker_state;
use super::{note_job_key, LocalAiWorker, NoteJob};

impl LocalAiWorker {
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
