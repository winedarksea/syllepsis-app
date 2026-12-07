//! Text import duplicate check (`search::import_duplicates`): when a preview item is reported as
//! possibly already in the book. A top-level section for the same reason as `overlap`: the
//! settings UI replaces whole sections it knows and would reset keys nested in them.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImportDuplicateCheckConfig {
    /// Share of the item's sampled shingles found in one note at or above which the item is
    /// reported as (mostly) contained in it. Shingle settings come from `overlap`.
    pub minimum_lexical_containment: f32,
    /// Cosine between the item's query embedding and a note's best chunk or passage at or above
    /// which the item is reported. Query embeddings carry the model's query instruction, so the
    /// same text scores lower against a document vector than two document vectors would; this
    /// sits a little below `overlap.passage_match_similarity` for that reason.
    pub minimum_semantic_similarity: f32,
    /// Items with fewer characters than this skip the semantic check: a heading-only item matches
    /// many notes by topic without repeating any of them.
    pub minimum_item_characters_for_semantic: usize,
    /// Most items embedded per check request. Each costs one query embedding on the local AI
    /// worker, which other searches wait behind; items past the limit are checked lexically only
    /// and reported as such.
    pub semantic_item_limit: usize,
    /// Most items one check request may carry (bounds the lexical work per call).
    pub item_limit_per_request: usize,
    /// Matches reported per item, best first.
    pub max_matches_per_item: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for ImportDuplicateCheckConfig {
    fn default() -> Self {
        ImportDuplicateCheckConfig {
            minimum_lexical_containment: 0.6,
            minimum_semantic_similarity: 0.85,
            minimum_item_characters_for_semantic: 80,
            semantic_item_limit: 200,
            item_limit_per_request: 5_000,
            max_matches_per_item: 3,
            extra: BTreeMap::new(),
        }
    }
}

impl ImportDuplicateCheckConfig {
    pub const FRACTION_RANGE: RangeInclusive<f32> = 0.0..=1.0;
    pub const MINIMUM_CHARACTERS_RANGE: RangeInclusive<usize> = 0..=100_000;
    pub const SEMANTIC_ITEM_LIMIT_RANGE: RangeInclusive<usize> = 0..=10_000;
    pub const ITEM_LIMIT_PER_REQUEST_RANGE: RangeInclusive<usize> = 1..=100_000;
    pub const MAX_MATCHES_PER_ITEM_RANGE: RangeInclusive<usize> = 1..=20;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "import_duplicates.minimum_lexical_containment",
            self.minimum_lexical_containment,
            &Self::FRACTION_RANGE,
        )?;
        require_within(
            "import_duplicates.minimum_semantic_similarity",
            self.minimum_semantic_similarity,
            &Self::FRACTION_RANGE,
        )?;
        require_within(
            "import_duplicates.minimum_item_characters_for_semantic",
            self.minimum_item_characters_for_semantic,
            &Self::MINIMUM_CHARACTERS_RANGE,
        )?;
        require_within(
            "import_duplicates.semantic_item_limit",
            self.semantic_item_limit,
            &Self::SEMANTIC_ITEM_LIMIT_RANGE,
        )?;
        require_within(
            "import_duplicates.item_limit_per_request",
            self.item_limit_per_request,
            &Self::ITEM_LIMIT_PER_REQUEST_RANGE,
        )?;
        require_within(
            "import_duplicates.max_matches_per_item",
            self.max_matches_per_item,
            &Self::MAX_MATCHES_PER_ITEM_RANGE,
        )
    }
}
