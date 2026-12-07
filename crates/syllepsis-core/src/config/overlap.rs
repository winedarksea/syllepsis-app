//! Thresholds for passage-level overlap detection (`search::overlap`, `search::overlap_scan`).
//!
//! A top-level `_config.yaml` section rather than part of `search`: the settings UI replaces the
//! whole `search` section on save and does not know these keys, so nesting them there would
//! reset them to defaults on every search-settings save.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError};

/// When one note is judged to (partly) contain another. Similarities are cosines of unit vectors;
/// containments are fractions of a note's text (by bytes for passages, by sampled shingles for the
/// lexical signal).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlapConfig {
    /// Two notes whose centroids are at least this close are always scored exactly.
    pub candidate_centroid_similarity: f32,
    /// Leading vector dimensions used to prefilter passage pairs before the exact comparison.
    /// Matryoshka-trained models keep most of their signal in the first dimensions.
    pub passage_prefilter_dimensions: usize,
    /// Cosine over the prefilter dimensions a passage pair needs to be compared exactly. Kept below
    /// `passage_match_similarity` because the truncated cosine is noisier than the full one.
    pub passage_prefilter_similarity: f32,
    /// A passage counts as present in the other note when its best passage there is this close.
    pub passage_match_similarity: f32,
    /// One passage pair this close flags the notes even when it is a small share of both: a
    /// paragraph repeated inside a long note is exactly what the overlap banner reports.
    pub strong_passage_similarity: f32,
    /// Containment (either direction, semantic or lexical) at or above which a pair is flagged.
    pub minimum_containment: f32,
    /// Both directions at or above this make the pair "mutual" rather than one inside the other.
    pub mutual_containment: f32,
    /// Words per shingle (the lexical signal hashes word n-grams).
    pub shingle_words: usize,
    /// Only shingles whose hash is divisible by this are kept (deterministic sampling), so the
    /// index is about `1/modulus` of the full shingle set.
    pub shingle_sample_modulus: u64,
    /// A sampled shingle found in more notes than this is boilerplate (a repeated template line)
    /// and ignored by both sides of the containment fraction.
    pub shingle_max_document_frequency: usize,
    /// A note with fewer usable sampled shingles than this is too short for lexical containment.
    pub minimum_sampled_shingles: usize,
    /// Sampled shingles two notes must share before the pair is scored exactly.
    pub minimum_shared_shingles: usize,
    /// Overlap candidates returned for one note, best first.
    pub max_candidates_per_note: usize,
    /// Passage matches returned per candidate.
    pub max_matches_per_candidate: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for OverlapConfig {
    fn default() -> Self {
        OverlapConfig {
            candidate_centroid_similarity: 0.80,
            passage_prefilter_dimensions: 64,
            passage_prefilter_similarity: 0.70,
            passage_match_similarity: 0.88,
            strong_passage_similarity: 0.95,
            minimum_containment: 0.5,
            mutual_containment: 0.8,
            shingle_words: 5,
            shingle_sample_modulus: 4,
            shingle_max_document_frequency: 25,
            minimum_sampled_shingles: 4,
            minimum_shared_shingles: 2,
            max_candidates_per_note: 10,
            max_matches_per_candidate: 16,
            extra: BTreeMap::new(),
        }
    }
}

impl OverlapConfig {
    pub const SIMILARITY_RANGE: RangeInclusive<f32> = 0.0..=1.0;
    pub const PREFILTER_DIMENSIONS_RANGE: RangeInclusive<usize> = 1..=4_096;
    pub const SHINGLE_WORDS_RANGE: RangeInclusive<usize> = 1..=32;
    pub const SHINGLE_SAMPLE_MODULUS_RANGE: RangeInclusive<u64> = 1..=64;
    pub const MAX_DOCUMENT_FREQUENCY_RANGE: RangeInclusive<usize> = 2..=1_000_000;
    pub const SHINGLE_COUNT_RANGE: RangeInclusive<usize> = 1..=10_000;
    pub const RESULT_LIMIT_RANGE: RangeInclusive<usize> = 1..=1_000;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        for (setting, value) in [
            (
                "overlap.candidate_centroid_similarity",
                self.candidate_centroid_similarity,
            ),
            (
                "overlap.passage_prefilter_similarity",
                self.passage_prefilter_similarity,
            ),
            (
                "overlap.passage_match_similarity",
                self.passage_match_similarity,
            ),
            (
                "overlap.strong_passage_similarity",
                self.strong_passage_similarity,
            ),
            ("overlap.minimum_containment", self.minimum_containment),
            ("overlap.mutual_containment", self.mutual_containment),
        ] {
            require_within(setting, value, &Self::SIMILARITY_RANGE)?;
        }
        require_within(
            "overlap.passage_prefilter_dimensions",
            self.passage_prefilter_dimensions,
            &Self::PREFILTER_DIMENSIONS_RANGE,
        )?;
        require_within(
            "overlap.shingle_words",
            self.shingle_words,
            &Self::SHINGLE_WORDS_RANGE,
        )?;
        require_within(
            "overlap.shingle_sample_modulus",
            self.shingle_sample_modulus,
            &Self::SHINGLE_SAMPLE_MODULUS_RANGE,
        )?;
        require_within(
            "overlap.shingle_max_document_frequency",
            self.shingle_max_document_frequency,
            &Self::MAX_DOCUMENT_FREQUENCY_RANGE,
        )?;
        require_within(
            "overlap.minimum_sampled_shingles",
            self.minimum_sampled_shingles,
            &Self::SHINGLE_COUNT_RANGE,
        )?;
        require_within(
            "overlap.minimum_shared_shingles",
            self.minimum_shared_shingles,
            &Self::SHINGLE_COUNT_RANGE,
        )?;
        require_within(
            "overlap.max_candidates_per_note",
            self.max_candidates_per_note,
            &Self::RESULT_LIMIT_RANGE,
        )?;
        require_within(
            "overlap.max_matches_per_candidate",
            self.max_matches_per_candidate,
            &Self::RESULT_LIMIT_RANGE,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_overlap_config_validates_and_a_bad_value_names_the_setting() {
        assert!(OverlapConfig::default().validate().is_ok());
        let zero_modulus = OverlapConfig {
            shingle_sample_modulus: 0,
            ..OverlapConfig::default()
        };
        let error = zero_modulus.validate().unwrap_err().to_string();
        assert!(error.contains("overlap.shingle_sample_modulus"), "{error}");
    }

    #[test]
    fn missing_overlap_section_takes_defaults() {
        let config: crate::config::Config = serde_yaml::from_str("search:\n  rrf_k: 60\n").unwrap();
        assert_eq!(config.overlap, OverlapConfig::default());
    }
}
