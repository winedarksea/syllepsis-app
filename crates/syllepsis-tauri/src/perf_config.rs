//! Thresholds for performance diagnostics, kept apart from the modules that emit the timings.

/// Book-lock waits or holds at or above this many milliseconds are logged at debug level.
/// Why: uncontended acquisitions are sub-millisecond, so a lower bound would log almost every command.
pub const BOOK_LOCK_TIMING_LOG_THRESHOLD_MS: u64 = 50;
