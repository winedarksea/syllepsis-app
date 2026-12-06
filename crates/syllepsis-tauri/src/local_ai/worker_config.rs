//! Operational timings for the local AI worker lanes (not user-facing policy).

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalAiWorkerTimings {
    /// Longest a lane sleeps without re-checking its queue. Bounds the reaction time to changes
    /// that cannot notify the condvar (the machine switching between battery and AC power).
    pub maximum_idle_poll_interval: Duration,
    /// How long a detected power source is trusted. Detection spawns `pmset` on macOS, so it must
    /// not run on every lane wake-up.
    pub power_source_cache_lifetime: Duration,
    /// Failures kept for the status view.
    pub recent_failure_capacity: usize,
    /// How often a caller waiting on a still-queued generation re-checks its cancel flag.
    pub queued_llm_job_cancel_poll_interval: Duration,
}

impl Default for LocalAiWorkerTimings {
    fn default() -> Self {
        LocalAiWorkerTimings {
            maximum_idle_poll_interval: Duration::from_secs(30),
            power_source_cache_lifetime: Duration::from_secs(30),
            recent_failure_capacity: 10,
            queued_llm_job_cancel_poll_interval: Duration::from_millis(250),
        }
    }
}
