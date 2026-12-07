//! Similarity-ranked placement settings (`app::commands::placement_suggestions`).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlacementConfig {
    /// Most "insert after" anchors suggested per note, best first.
    pub anchor_suggestion_limit: usize,
    /// Raw centroid cosine below which a sorted note is not offered as an anchor: a weak match
    /// is a worse default than leaving the note unplaced.
    pub minimum_anchor_similarity: f32,
    /// Raw cosine between the note and a category's averaged vector below which no category is
    /// suggested.
    pub minimum_category_similarity: f32,
    /// Most notes one suggestions call may ask about (the Notebox asks per visible page). Bounds
    /// the work done for one request.
    pub suggestion_batch_note_limit: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for PlacementConfig {
    fn default() -> Self {
        PlacementConfig {
            anchor_suggestion_limit: 3,
            minimum_anchor_similarity: 0.35,
            minimum_category_similarity: 0.35,
            suggestion_batch_note_limit: 100,
            extra: BTreeMap::new(),
        }
    }
}

impl PlacementConfig {
    pub const ANCHOR_SUGGESTION_LIMIT_RANGE: RangeInclusive<usize> = 1..=20;
    pub const MINIMUM_SIMILARITY_RANGE: RangeInclusive<f32> = 0.0..=1.0;
    pub const SUGGESTION_BATCH_NOTE_LIMIT_RANGE: RangeInclusive<usize> = 1..=1_000;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "placement.anchor_suggestion_limit",
            self.anchor_suggestion_limit,
            &Self::ANCHOR_SUGGESTION_LIMIT_RANGE,
        )?;
        require_within(
            "placement.minimum_anchor_similarity",
            self.minimum_anchor_similarity,
            &Self::MINIMUM_SIMILARITY_RANGE,
        )?;
        require_within(
            "placement.minimum_category_similarity",
            self.minimum_category_similarity,
            &Self::MINIMUM_SIMILARITY_RANGE,
        )?;
        require_within(
            "placement.suggestion_batch_note_limit",
            self.suggestion_batch_note_limit,
            &Self::SUGGESTION_BATCH_NOTE_LIMIT_RANGE,
        )
    }
}
