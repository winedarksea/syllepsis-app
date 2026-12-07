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
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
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
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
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

/// The sidecar decoder refuses more passages than this. Segmentation may exceed
/// `max_passages_per_note` (never this) rather than form a passage too long to embed whole.
pub const MAX_STORED_PASSAGES_PER_NOTE: usize = 1_024;

/// No passage is longer than this many words, whatever the merges: passages are embedded within
/// the model context but should also fit the *smallest* allowed full-note budget
/// (`EmbeddingConfig::MAX_DOCUMENT_TOKENS_RANGE` starts at 2,048), so at a conservative 2 tokens
/// per word (English averages ~1.3) plus the document prompt a 1000-word passage is embedded
/// whole and its vector covers its entire byte range.
pub const MAX_PASSAGE_WORDS_WITHIN_CONTEXT: usize = 1_000;

impl PassageConfig {
    pub const MIN_PASSAGE_WORDS_RANGE: RangeInclusive<usize> = 1..=MAX_PASSAGE_WORDS_WITHIN_CONTEXT;
    /// Below ~20 words a split piece carries too little meaning, and a long note would explode
    /// into thousands of fragments before the count cap merges them back.
    pub const MAX_PASSAGE_WORDS_RANGE: RangeInclusive<usize> =
        20..=MAX_PASSAGE_WORDS_WITHIN_CONTEXT;
    /// Fewer than two passages is never stored, so a limit of one would disable passages. The top
    /// bounds corpus memory: 256 passages of 256 int8 dimensions is ~68 KB per note.
    pub const MAX_PASSAGES_PER_NOTE_RANGE: RangeInclusive<usize> = 2..=256;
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
        if self.min_passage_words > self.max_passage_words {
            return Err(ConfigValidationError::OutOfRange {
                setting: "embedding.passages.min_passage_words",
                value: self.min_passage_words.to_string(),
                minimum: Self::MIN_PASSAGE_WORDS_RANGE.start().to_string(),
                maximum: self.max_passage_words.to_string(),
            });
        }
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
    fn word_ceiling_fits_the_smallest_document_budget_at_two_tokens_per_word() {
        let manifest = crate::onnx::manifest::builtin(crate::onnx::manifest::EMBEDDINGGEMMA_ID)
            .expect("bundled embedder manifest");
        let document_prompt_allowance = 32;
        let smallest_budget = *crate::config::EmbeddingConfig::MAX_DOCUMENT_TOKENS_RANGE.start();
        let passage_tokens = MAX_PASSAGE_WORDS_WITHIN_CONTEXT * 2 + document_prompt_allowance;
        assert!(passage_tokens <= smallest_budget);
        assert!(smallest_budget <= manifest.max_context_tokens);
        let too_long = PassageConfig {
            max_passage_words: MAX_PASSAGE_WORDS_WITHIN_CONTEXT + 1,
            ..PassageConfig::default()
        };
        assert!(too_long.validate().is_err());
        let min_above_max = PassageConfig {
            min_passage_words: 300,
            ..PassageConfig::default()
        };
        assert!(min_above_max.validate().is_err());
    }

    #[test]
    fn missing_passages_section_takes_defaults() {
        let config: crate::config::EmbeddingConfig =
            serde_yaml::from_str("chunk_token_limit: 100\n").unwrap();
        assert_eq!(config.passages, PassageConfig::default());
    }
}
