//! Operational timings for the local AI worker lanes (not user-facing policy).

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAiWorkerTimings {
    /// Longest a lane sleeps without re-checking its queue. Bounds the reaction time to changes
    /// that cannot notify the condvar (the machine switching between battery and AC power).
    pub maximum_idle_poll_interval: Duration,
    /// How long a device-conditions snapshot is trusted. Reading spawns `pmset` on macOS and
    /// crosses JNI on Android, so it must not run on every lane wake-up. It also bounds how long
    /// unplugging takes to stop background embedding.
    pub device_conditions_cache_lifetime: Duration,
    /// After a model load was deferred for lack of free memory, note jobs wait this long before
    /// the next try, so a full device is not re-probed on every wake-up.
    pub low_memory_load_retry_delay: Duration,
    /// Failures kept for the status view.
    pub recent_failure_capacity: usize,
    /// How often a caller waiting on a still-queued generation re-checks its cancel flag.
    pub queued_llm_job_cancel_poll_interval: Duration,
    /// Recent search queries whose embeddings the embedding lane keeps: enough for the filter
    /// changes and revalidations of one search session, small enough to hold little plaintext.
    pub query_embedding_cache_capacity: usize,
}

impl Default for LocalAiWorkerTimings {
    fn default() -> Self {
        LocalAiWorkerTimings {
            maximum_idle_poll_interval: Duration::from_secs(30),
            device_conditions_cache_lifetime: Duration::from_secs(30),
            low_memory_load_retry_delay: Duration::from_secs(120),
            recent_failure_capacity: 10,
            queued_llm_job_cancel_poll_interval: Duration::from_millis(250),
            query_embedding_cache_capacity: 16,
        }
    }
}
