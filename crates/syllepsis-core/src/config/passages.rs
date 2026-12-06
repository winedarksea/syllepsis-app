//! Passage segmentation limits for per-paragraph embeddings (sidecar v2).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError};

/// How a note body is cut into passages, each embedded on its own so one paragraph repeated
/// inside a much longer note can still be found. Word counts are whitespace-separated words.
/// These limits are hashed into the stored passage set, so changing one re-segments each note
/// on its next embedding pass (unchanged passage texts keep their vectors).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PassageConfig {
    /// A paragraph shorter than this is merged with its neighbour: a one-line paragraph carries
    /// too little meaning to match on alone.
    pub min_passage_words: usize,
    /// A paragraph longer than this is split into near-equal pieces.
    pub max_passage_words: usize,
    /// Adjacent passages are merged (smallest pair first) until at most this many remain, which
    /// bounds sidecar size and embedding time for book-length notes.
    pub max_passages_per_note: usize,
    /// Passages per ONNX forward pass. Only passages of equal token length share a pass (the
    /// bundled model's output shifts under padding), so this caps a group; 1 disables batching.
    pub passage_batch_size: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for PassageConfig {
    fn default() -> Self {
        PassageConfig {
            min_passage_words: 25,
            max_passage_words: 220,
            max_passages_per_note: 64,
            passage_batch_size: 8,
            extra: BTreeMap::new(),
        }
    }
}

/// The sidecar decoder refuses more passages than this, so the setting cannot exceed it.
pub const MAX_STORED_PASSAGES_PER_NOTE: usize = 1_024;

impl PassageConfig {
    pub const MIN_PASSAGE_WORDS_RANGE: RangeInclusive<usize> = 1..=10_000;
    pub const MAX_PASSAGE_WORDS_RANGE: RangeInclusive<usize> = 1..=10_000;
    /// Fewer than two passages is never stored, so a limit of one would disable passages.
    pub const MAX_PASSAGES_PER_NOTE_RANGE: RangeInclusive<usize> = 2..=MAX_STORED_PASSAGES_PER_NOTE;
    pub const PASSAGE_BATCH_SIZE_RANGE: RangeInclusive<usize> = 1..=256;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "embedding.passages.min_passage_words",
            self.min_passage_words,
            &Self::MIN_PASSAGE_WORDS_RANGE,
        )?;
        require_within(
            "embedding.passages.max_passage_words",
            self.max_passage_words,
            &Self::MAX_PASSAGE_WORDS_RANGE,
        )?;
        require_within(
            "embedding.passages.max_passages_per_note",
            self.max_passages_per_note,
            &Self::MAX_PASSAGES_PER_NOTE_RANGE,
        )?;
        require_within(
            "embedding.passages.passage_batch_size",
            self.passage_batch_size,
            &Self::PASSAGE_BATCH_SIZE_RANGE,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_passage_limits_validate_and_out_of_range_values_name_the_setting() {
        assert!(PassageConfig::default().validate().is_ok());
        let one_passage = PassageConfig {
            max_passages_per_note: 1,
            ..PassageConfig::default()
        };
        let error = one_passage.validate().unwrap_err().to_string();
        assert!(
            error.contains("embedding.passages.max_passages_per_note"),
            "{error}"
        );
    }

    #[test]
    fn missing_passages_section_takes_defaults() {
        let config: crate::config::EmbeddingConfig =
            serde_yaml::from_str("chunk_token_limit: 100\n").unwrap();
        assert_eq!(config.passages, PassageConfig::default());
    }
}
