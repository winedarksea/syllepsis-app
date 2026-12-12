//! The worker's device-facing controls: the runtime profile, per-device freshness, the
//! conditions reader, and the platform's unload and visibility signals.

use std::sync::Arc;

use syllepsis_core::embeddings::{note_embedding_is_stale_in, EmbeddingFreshnessContext};
use syllepsis_core::model::Note;
use syllepsis_core::storage::Book;

use super::lanes::lock_worker_state;
use super::query_warm_up::QueryJobPurpose;
use super::{DeviceConditions, DeviceConditionsSource, EmbeddingRuntimeProfile, LocalAiWorker};

impl LocalAiWorker {
    pub fn runtime_profile(&self) -> &EmbeddingRuntimeProfile {
        &self.shared.profile
    }

    /// Freshness judged with this device's parts, so a sweep never queues a note whose only
    /// stale part is one this device declines.
    pub fn freshness_context(&self, book: &Book) -> EmbeddingFreshnessContext {
        EmbeddingFreshnessContext::for_book_on_device(book, self.shared.profile.capability())
    }

    /// Whether `note` has embedding work this device can do (see [`Self::freshness_context`]).
    pub fn note_has_embedding_work(&self, book: &Book, note: &Note) -> Result<bool, String> {
        note_embedding_is_stale_in(book, note, &self.freshness_context(book))
            .map_err(|error| error.to_string())
    }

    /// Install the platform's conditions reader (Android's plugin needs the `AppHandle`, so it
    /// arrives at setup) and wake the lanes to re-check their gates against it.
    pub fn set_device_conditions_source(&self, source: Arc<dyn DeviceConditionsSource>) {
        self.shared.conditions.replace_source(source);
        self.shared.wake.notify_all();
    }

    /// The current device conditions, from the short-lived cache.
    pub fn device_conditions(&self) -> DeviceConditions {
        self.shared.conditions.current()
    }

    /// The current device conditions, read now (not from the cache).
    pub fn fresh_device_conditions(&self) -> DeviceConditions {
        self.shared.conditions.fresh()
    }

    /// Ask both lanes to drop their loaded models: memory pressure from the OS. A lane running a
    /// job unloads right after it; queued work reloads on demand.
    pub fn request_model_unload(&self) {
        let mut state = lock_worker_state(&self.shared);
        state.generation_unload_requested = true;
        state.embedding_unload_requested = true;
        drop(state);
        self.shared.wake.notify_all();
    }

    /// Ask the embedding lane to forget cached query embeddings (search text is plaintext), for
    /// a lock, a book close or a cache trim. A running job finishes first.
    pub fn clear_query_embedding_cache(&self) {
        let mut state = lock_worker_state(&self.shared);
        state.query_embedding_cache_clear_requested = true;
        // Nobody waits on a warm-up, so one queued before a lock or book switch would otherwise
        // still open the book it named and keep its notes in the worker's book cache.
        state
            .query_jobs
            .retain(|job| !matches!(job.purpose, QueryJobPurpose::WarmUpEmbedder));
        drop(state);
        self.shared.wake.notify_all();
    }

    /// Foreground/background from the platform. Hiding the app on a profile that pauses then
    /// also unloads the embedder, so a backgrounded app holds no model memory.
    pub fn set_app_visible(&self, visible: bool) {
        let mut state = lock_worker_state(&self.shared);
        state.app_visible = visible;
        if !visible && self.shared.profile.pause_while_app_hidden {
            state.embedding_unload_requested = true;
        }
        drop(state);
        self.shared.wake.notify_all();
    }
}
