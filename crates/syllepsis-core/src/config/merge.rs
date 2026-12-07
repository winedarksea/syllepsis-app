//! Merge follow-through settings (`app::commands::merge_commit`, `app::merge_redirects`).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MergeConfig {
    /// Most `merged_into` hops a link follows before giving up. A note merged into a note that was
    /// later merged again needs one hop per merge; the cap bounds a hand-edited loop that the
    /// cycle guard would also catch, and a pathological chain read one file at a time.
    pub redirect_hop_limit: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for MergeConfig {
    fn default() -> Self {
        MergeConfig {
            redirect_hop_limit: 32,
            extra: BTreeMap::new(),
        }
    }
}

impl MergeConfig {
    /// Zero would stop every merged source's links from reaching their target.
    pub const REDIRECT_HOP_LIMIT_RANGE: RangeInclusive<usize> = 1..=1_000;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "merge.redirect_hop_limit",
            self.redirect_hop_limit,
            &Self::REDIRECT_HOP_LIMIT_RANGE,
        )
    }
}
