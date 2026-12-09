//! Wait and hold timing for the open-book mutex and the book worker commands, logged at debug level.
//!
//! Why: the book lock serializes every command, so one slow holder shows up as a stall in another
//! command. Logging wait and hold with the caller's source location names the culprit without
//! changing any call site.

use std::panic::Location;
use std::time::{Duration, Instant};

use crate::perf_config::BOOK_LOCK_TIMING_LOG_THRESHOLD_MS;

/// Wait and hold durations for one lock acquisition or worker run, plus where it was requested.
#[derive(Debug, Clone, Copy)]
pub struct BookLockTimingSample {
    pub wait: Duration,
    pub hold: Duration,
    pub caller: &'static Location<'static>,
}

/// Times the hold that starts when it is created; logs the sample on drop if it was slow.
///
/// For worker runs, `wait` is the spawn-to-start queueing delay and `hold` is the body's runtime.
pub struct BookLockTimingGuard {
    wait: Duration,
    hold_started_at: Instant,
    caller: &'static Location<'static>,
}

impl BookLockTimingGuard {
    pub fn start(caller: &'static Location<'static>, wait: Duration) -> Self {
        BookLockTimingGuard {
            wait,
            hold_started_at: Instant::now(),
            caller,
        }
    }

    /// The timings so far, without logging. The hold is still running until the guard drops.
    pub fn sample(&self) -> BookLockTimingSample {
        BookLockTimingSample {
            wait: self.wait,
            hold: self.hold_started_at.elapsed(),
            caller: self.caller,
        }
    }
}

impl Drop for BookLockTimingGuard {
    fn drop(&mut self) {
        log_book_lock_timing_if_slow(&self.sample());
    }
}

fn log_book_lock_timing_if_slow(sample: &BookLockTimingSample) {
    let slow_threshold = Duration::from_millis(BOOK_LOCK_TIMING_LOG_THRESHOLD_MS);
    if sample.wait < slow_threshold && sample.hold < slow_threshold {
        return;
    }
    let wait_ms = whole_millis(sample.wait);
    let hold_ms = whole_millis(sample.hold);
    let caller = sample.caller;
    // Default (module-path) target: the logging filters only pass debug events from our crates'
    // own targets, so a custom target would be dropped.
    tracing::debug!(
        wait_ms,
        hold_ms,
        caller = %caller,
        "book lock timing over threshold"
    );
}

fn whole_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
