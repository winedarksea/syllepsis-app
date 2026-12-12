//! Wall-clock time per stage of one search, logged at debug level so a slow search on a phone
//! (logcat) shows which stage to blame. Only durations are recorded: never query text.

use std::time::{Duration, Instant};

use crate::model::NoteVisibility;

#[derive(Debug, Clone, Default)]
pub struct SearchStageTimings {
    /// Refreshing the cached corpus (or building an uncached Archive/Trash engine).
    pub corpus_refresh: Duration,
    /// Reading the category privacy flags.
    pub category_privacy_scan: Duration,
    /// Bringing `_derived/search.sqlite` in line with the engine.
    pub index_sync: Duration,
    /// Building the engine's document text (a no-op once built).
    pub lexical_build: Duration,
    pub exact_lane: Duration,
    pub fts_lane: Duration,
    pub vector_lane: Duration,
    pub facet_counts: Duration,
    /// Filtering, snippets and result rows.
    pub hit_shaping: Duration,
}

impl SearchStageTimings {
    pub fn log(&self, visibility: NoteVisibility) {
        tracing::debug!(
            ?visibility,
            corpus_refresh_ms = fractional_millis(self.corpus_refresh),
            category_privacy_scan_ms = fractional_millis(self.category_privacy_scan),
            index_sync_ms = fractional_millis(self.index_sync),
            lexical_build_ms = fractional_millis(self.lexical_build),
            exact_lane_ms = fractional_millis(self.exact_lane),
            fts_lane_ms = fractional_millis(self.fts_lane),
            vector_lane_ms = fractional_millis(self.vector_lane),
            facet_counts_ms = fractional_millis(self.facet_counts),
            hit_shaping_ms = fractional_millis(self.hit_shaping),
            "search: stage timings"
        );
    }
}

/// Run `stage`, adding its wall-clock time to `slot`.
pub fn time_stage<T>(slot: &mut Duration, stage: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let output = stage();
    *slot += started.elapsed();
    output
}

/// Fractional milliseconds: most warm stages take well under one.
pub fn fractional_millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
