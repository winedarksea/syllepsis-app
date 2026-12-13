//! Accepted ranges for every numeric config setting, and the `validate()` checks that enforce them.
//!
//! These ranges are the single source of truth: the tauri config updaters reject an out-of-range
//! sub-config before it is saved, and the settings UI (`frontend/src/views/settings/
//! settingsNumberRanges.ts`) mirrors them so a bad value is caught inline. A zero lower bound
//! means zero is meaningful (e.g. `confirmation_delay_hours = 0` is "take effect immediately");
//! a lower bound of one marks settings where zero is destructive (`deletion_delay_days = 0` purges
//! the whole Trash on the next book open). Upper bounds keep day/hour arithmetic far from chrono's
//! representable range, where `now + Duration::days(n)` would panic.

use std::fmt::Display;
use std::ops::RangeInclusive;

use super::{
    CleanupConfig, Config, EmbeddingConfig, LlmConfig, PrivacyConfig, SearchConfig, SummaryConfig,
    SyncConfig,
};

/// One hundred years: longer than any retention a person would deliberately set.
pub(super) const ONE_HUNDRED_YEARS_IN_DAYS: u32 = 36_500;
const TEN_YEARS_IN_HOURS: u32 = 87_600;

/// Why a config value was refused. `setting` is the dotted `_config.yaml` key so the message
/// points at the exact field.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ConfigValidationError {
    #[error("{setting} must be between {minimum} and {maximum} (got {value})")]
    OutOfRange {
        setting: &'static str,
        value: String,
        minimum: String,
        maximum: String,
    },
    #[error(
        "embedding.chunk_overlap_tokens ({overlap}) must be smaller than \
         embedding.chunk_token_limit ({limit})"
    )]
    ChunkOverlapNotBelowLimit { overlap: usize, limit: usize },
    #[error(
        "overlap.mutual_containment ({mutual}) must be at least \
         overlap.minimum_containment ({minimum})"
    )]
    MutualContainmentBelowMinimum { mutual: f32, minimum: f32 },
}

/// Range check shared by every setting. NaN is never `contains`-ed, so a NaN float is refused.
pub(super) fn require_within<T: PartialOrd + Display>(
    setting: &'static str,
    value: T,
    accepted_range: &RangeInclusive<T>,
) -> Result<(), ConfigValidationError> {
    if accepted_range.contains(&value) {
        return Ok(());
    }
    Err(ConfigValidationError::OutOfRange {
        setting,
        value: value.to_string(),
        minimum: accepted_range.start().to_string(),
        maximum: accepted_range.end().to_string(),
    })
}

impl Config {
    /// Validate every sub-config. The tauri updaters validate only the section they replace, so a
    /// hand-edited bad value elsewhere never blocks fixing an unrelated section.
    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        self.summary.validate()?;
        self.cleanup.validate()?;
        self.privacy.validate()?;
        self.embedding.validate()?;
        self.search.validate()?;
        self.graph.validate()?;
        self.overlap.validate()?;
        self.merge.validate()?;
        self.placement.validate()?;
        self.import_duplicates.validate()?;
        self.notebox_badges.validate()?;
        self.llm.validate()?;
        self.sync.validate()
    }
}

impl SummaryConfig {
    pub const MAX_CHARS_RANGE: RangeInclusive<usize> = 1..=100_000;
    pub const MAX_FRACTION_OF_BODY_RANGE: RangeInclusive<f32> = 0.0..=1.0;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within("summary.max_chars", self.max_chars, &Self::MAX_CHARS_RANGE)?;
        require_within(
            "summary.max_fraction_of_body",
            self.max_fraction_of_body,
            &Self::MAX_FRACTION_OF_BODY_RANGE,
        )
    }
}

impl CleanupConfig {
    /// Zero would make every new vanishing note due the moment it is created.
    pub const DEFAULT_VANISH_DAYS_RANGE: RangeInclusive<u32> = 1..=ONE_HUNDRED_YEARS_IN_DAYS;
    /// Zero would purge the whole Trash on the next book open.
    pub const DELETION_DELAY_DAYS_RANGE: RangeInclusive<u32> = 1..=ONE_HUNDRED_YEARS_IN_DAYS;
    /// Zero archives done todos at the next pass; nothing is deleted, so it is allowed.
    pub const TODO_ARCHIVE_DAYS_RANGE: RangeInclusive<u32> = 0..=ONE_HUNDRED_YEARS_IN_DAYS;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "cleanup.default_vanish_days",
            self.default_vanish_days,
            &Self::DEFAULT_VANISH_DAYS_RANGE,
        )?;
        self.validate_deletion_delay_days()?;
        require_within(
            "cleanup.todo_archive_days",
            self.todo_archive_days,
            &Self::TODO_ARCHIVE_DAYS_RANGE,
        )
    }

    /// The deletion delay alone. The trash purge checks it on every run because `_config.yaml`
    /// is loaded without validation, and a hand-edited bad value must not purge anything.
    pub fn validate_deletion_delay_days(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "cleanup.deletion_delay_days",
            self.deletion_delay_days,
            &Self::DELETION_DELAY_DAYS_RANGE,
        )
    }
}

impl PrivacyConfig {
    /// Zero means a locked-note rewrite may merge immediately.
    pub const UNLOCK_DELAY_HOURS_RANGE: RangeInclusive<u32> = 0..=TEN_YEARS_IN_HOURS;
    /// Zero means delete/unlock confirmations take effect immediately.
    pub const CONFIRMATION_DELAY_HOURS_RANGE: RangeInclusive<u32> = 0..=TEN_YEARS_IN_HOURS;
    /// Zero means "never auto-relock"; the cap is thirty days.
    pub const PIN_IDLE_RELOCK_MINUTES_RANGE: RangeInclusive<u32> = 0..=43_200;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "privacy.unlock_delay_hours",
            self.unlock_delay_hours,
            &Self::UNLOCK_DELAY_HOURS_RANGE,
        )?;
        require_within(
            "privacy.confirmation_delay_hours",
            self.confirmation_delay_hours,
            &Self::CONFIRMATION_DELAY_HOURS_RANGE,
        )?;
        require_within(
            "privacy.pin_idle_relock_minutes",
            self.pin_idle_relock_minutes,
            &Self::PIN_IDLE_RELOCK_MINUTES_RANGE,
        )
    }
}

impl EmbeddingConfig {
    pub const CHUNK_TOKEN_LIMIT_RANGE: RangeInclusive<usize> = 1..=32_768;
    pub const DIMENSIONS_RANGE: RangeInclusive<usize> = 1..=8_192;
    /// The floor keeps every passage (≤ `MAX_PASSAGE_WORDS_WITHIN_CONTEXT` words) and ordinary
    /// notes whole; the ceiling is far above any bundled model's context, which the tauri
    /// updater caps at.
    pub const MAX_DOCUMENT_TOKENS_RANGE: RangeInclusive<usize> = 2_048..=32_768;

    /// `matryoshka_dims` shares `DIMENSIONS_RANGE`; the tauri updater additionally caps it at the
    /// chosen model's native width, which only the model manifest knows.
    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "embedding.chunk_token_limit",
            self.chunk_token_limit,
            &Self::CHUNK_TOKEN_LIMIT_RANGE,
        )?;
        if self.chunk_overlap_tokens >= self.chunk_token_limit {
            return Err(ConfigValidationError::ChunkOverlapNotBelowLimit {
                overlap: self.chunk_overlap_tokens,
                limit: self.chunk_token_limit,
            });
        }
        require_within(
            "embedding.dimensions",
            self.dimensions,
            &Self::DIMENSIONS_RANGE,
        )?;
        if let Some(matryoshka_dimensions) = self.matryoshka_dims {
            require_within(
                "embedding.matryoshka_dims",
                matryoshka_dimensions,
                &Self::DIMENSIONS_RANGE,
            )?;
        }
        require_within(
            "embedding.max_document_tokens",
            self.max_document_tokens,
            &Self::MAX_DOCUMENT_TOKENS_RANGE,
        )?;
        self.images.validate()?;
        self.passages.validate()
    }
}

impl SearchConfig {
    /// RRF scores are `1 / (k + rank + 1)`, so zero is valid and negatives risk division by zero.
    pub const RRF_K_RANGE: RangeInclusive<f32> = 0.0..=1_000.0;
    /// Must be > 0: zero would silence the vector lane. The floor is a readable 0.01 rather than
    /// the smallest positive float because the range is shown in error messages; the ceiling
    /// stops one lane from making the other two irrelevant by accident.
    pub const RRF_VECTOR_WEIGHT_RANGE: RangeInclusive<f32> = 0.01..=100.0;
    pub const CATEGORY_UPWEIGHT_RANGE: RangeInclusive<f32> = 0.0..=10.0;
    /// Zero is valid BM25 (term frequency ignored beyond presence).
    pub const BM25_K1_RANGE: RangeInclusive<f32> = 0.0..=10.0;
    pub const BM25_B_RANGE: RangeInclusive<f32> = 0.0..=1.0;
    /// Zero would make every search return nothing.
    pub const RESULT_LIMIT_RANGE: RangeInclusive<usize> = 1..=10_000;
    pub const RELATED_LIMIT_RANGE: RangeInclusive<usize> = 1..=100;
    pub const SIMILARITY_THRESHOLD_RANGE: RangeInclusive<f32> = 0.0..=1.0;
    /// Zero turns passages off; the ceiling keeps a result row readable and bounds per-hit work.
    pub const MAX_PASSAGES_PER_HIT_RANGE: RangeInclusive<usize> = 0..=10;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within("search.rrf_k", self.rrf_k, &Self::RRF_K_RANGE)?;
        require_within(
            "search.rrf_vector_weight",
            self.rrf_vector_weight,
            &Self::RRF_VECTOR_WEIGHT_RANGE,
        )?;
        require_within(
            "search.category_upweight",
            self.category_upweight,
            &Self::CATEGORY_UPWEIGHT_RANGE,
        )?;
        require_within("search.bm25_k1", self.bm25_k1, &Self::BM25_K1_RANGE)?;
        require_within("search.bm25_b", self.bm25_b, &Self::BM25_B_RANGE)?;
        require_within(
            "search.result_limit",
            self.result_limit,
            &Self::RESULT_LIMIT_RANGE,
        )?;
        require_within(
            "search.related_limit",
            self.related_limit,
            &Self::RELATED_LIMIT_RANGE,
        )?;
        require_within(
            "search.duplicate_similarity",
            self.duplicate_similarity,
            &Self::SIMILARITY_THRESHOLD_RANGE,
        )?;
        require_within(
            "search.blind_spot_similarity",
            self.blind_spot_similarity,
            &Self::SIMILARITY_THRESHOLD_RANGE,
        )?;
        require_within(
            "search.related_minimum_similarity",
            self.related_minimum_similarity,
            &Self::SIMILARITY_THRESHOLD_RANGE,
        )?;
        require_within(
            "search.max_passages_per_hit",
            self.max_passages_per_hit,
            &Self::MAX_PASSAGES_PER_HIT_RANGE,
        )
    }
}

impl LlmConfig {
    pub const MAX_NEW_TOKENS_RANGE: RangeInclusive<usize> = 1..=131_072;
    /// Zero words or characters would drop every suggested tag.
    pub const CATEGORY_WORDS_RANGE: RangeInclusive<usize> = 1..=32;
    pub const CATEGORY_CHARS_RANGE: RangeInclusive<usize> = 1..=512;
    /// A zero timeout would fail every job before the model loads.
    pub const LOCAL_JOB_TIMEOUT_SECONDS_RANGE: RangeInclusive<u64> = 5..=86_400;

    /// Below a short note pair nothing could be drafted; above ~2M characters no model's context
    /// holds the input.
    pub const UNIFY_MAX_INPUT_CHARS_RANGE: RangeInclusive<usize> = 1_000..=2_000_000;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "llm.max_new_tokens",
            self.max_new_tokens,
            &Self::MAX_NEW_TOKENS_RANGE,
        )?;
        require_within(
            "llm.category_reply_limits.max_words_per_category",
            self.category_reply_limits.max_words_per_category,
            &Self::CATEGORY_WORDS_RANGE,
        )?;
        require_within(
            "llm.category_reply_limits.max_chars_per_category",
            self.category_reply_limits.max_chars_per_category,
            &Self::CATEGORY_CHARS_RANGE,
        )?;
        require_within(
            "llm.local_job_timeout_seconds",
            self.local_job_timeout_seconds,
            &Self::LOCAL_JOB_TIMEOUT_SECONDS_RANGE,
        )?;
        require_within(
            "llm.unify_max_input_chars",
            self.unify_max_input_chars,
            &Self::UNIFY_MAX_INPUT_CHARS_RANGE,
        )
    }
}

impl SyncConfig {
    /// Zero disables the skew allowance; negative skew is meaningless.
    pub const EXTERNAL_EDIT_SKEW_SECS_RANGE: RangeInclusive<i64> = 0..=3_600;

    /// A fraction outside 0..=1 (or NaN) would silently disable the mass-deletion guard.
    pub const MAX_DELETION_FRACTION_RANGE: RangeInclusive<f64> = 0.0..=1.0;

    /// Zero would hand the watcher one event at a time; above a minute views lag visibly.
    pub const WATCHER_BATCH_MILLISECONDS_RANGE: RangeInclusive<u64> = 1..=60_000;

    /// Zero would flag every deferral, even one the next pass settles as designed.
    pub const PERSISTENTLY_DEFERRED_AFTER_PASSES_RANGE: RangeInclusive<u32> = 1..=1_000;

    /// Below FAT's 2 s mtime granularity a same-size rewrite there could reuse a stale memo; above
    /// a minute every recently touched file is rehashed on each pass for no added safety.
    pub const FOLDER_LISTING_RACY_MTIME_WINDOW_MILLISECONDS_RANGE: RangeInclusive<u64> =
        2_000..=60_000;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "sync.external_edit_skew_secs",
            self.external_edit_skew_secs,
            &Self::EXTERNAL_EDIT_SKEW_SECS_RANGE,
        )?;
        require_within(
            "sync.mass_deletion_guard.max_deletion_fraction_per_pass",
            self.mass_deletion_guard.max_deletion_fraction_per_pass,
            &Self::MAX_DELETION_FRACTION_RANGE,
        )?;
        require_within(
            "sync.external_change_watcher.quiet_period_milliseconds",
            self.external_change_watcher.quiet_period_milliseconds,
            &Self::WATCHER_BATCH_MILLISECONDS_RANGE,
        )?;
        require_within(
            "sync.external_change_watcher.maximum_batch_delay_milliseconds",
            self.external_change_watcher
                .maximum_batch_delay_milliseconds,
            &Self::WATCHER_BATCH_MILLISECONDS_RANGE,
        )?;
        require_within(
            "sync.persistently_deferred_after_consecutive_passes",
            self.persistently_deferred_after_consecutive_passes,
            &Self::PERSISTENTLY_DEFERRED_AFTER_PASSES_RANGE,
        )?;
        require_within(
            "sync.folder_listing_racy_mtime_window_milliseconds",
            self.folder_listing_racy_mtime_window_milliseconds,
            &Self::FOLDER_LISTING_RACY_MTIME_WINDOW_MILLISECONDS_RANGE,
        )
    }
}

#[cfg(test)]
mod tests;
