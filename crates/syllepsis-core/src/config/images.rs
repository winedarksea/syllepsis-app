//! Image embedding settings for Picture and Drawing notes (multimodal embedders only).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::validation::{require_within, ConfigValidationError};

/// How a Picture or Drawing note's image is embedded alongside its text. The budget and the
/// preprocessing policy are part of the stored image vector's source hash, so changing the
/// budget re-embeds only image vectors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ImageEmbeddingConfig {
    /// Off: images are not embedded and stored image vectors are dropped from search.
    pub enabled: bool,
    /// Vision soft tokens per image (more = finer detail, slower). Must be one the model allows;
    /// the settings updater checks it against the model manifest.
    pub soft_token_budget: usize,
    /// Larger images are not decoded at all (stored as unembeddable), bounding memory use.
    pub max_decoded_megapixels: u32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

/// EmbeddingGemma 2's default image budget: its processor default, and 6.7 s per image on CPU
/// in the WU0 spike (1,120 took 45 s).
pub const DEFAULT_IMAGE_SOFT_TOKEN_BUDGET: usize = 280;
/// About an 8K photo; a decoded RGBA image this size is 160 MB.
pub const DEFAULT_MAX_DECODED_MEGAPIXELS: u32 = 40;

impl Default for ImageEmbeddingConfig {
    fn default() -> Self {
        ImageEmbeddingConfig {
            enabled: true,
            soft_token_budget: DEFAULT_IMAGE_SOFT_TOKEN_BUDGET,
            max_decoded_megapixels: DEFAULT_MAX_DECODED_MEGAPIXELS,
            extra: BTreeMap::new(),
        }
    }
}

impl ImageEmbeddingConfig {
    /// Model-independent bounds; the exact allowed budgets come from the model manifest.
    pub const SOFT_TOKEN_BUDGET_RANGE: RangeInclusive<usize> = 1..=4_096;
    pub const MAX_DECODED_MEGAPIXELS_RANGE: RangeInclusive<u32> = 1..=400;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "embedding.images.soft_token_budget",
            self.soft_token_budget,
            &Self::SOFT_TOKEN_BUDGET_RANGE,
        )?;
        require_within(
            "embedding.images.max_decoded_megapixels",
            self.max_decoded_megapixels,
            &Self::MAX_DECODED_MEGAPIXELS_RANGE,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_validate_and_bounds_are_enforced() {
        assert!(ImageEmbeddingConfig::default().validate().is_ok());
        let zero_budget = ImageEmbeddingConfig {
            soft_token_budget: 0,
            ..ImageEmbeddingConfig::default()
        };
        assert!(zero_budget.validate().is_err());
        let huge = ImageEmbeddingConfig {
            max_decoded_megapixels: 401,
            ..ImageEmbeddingConfig::default()
        };
        assert!(huge.validate().is_err());
    }

    #[test]
    fn missing_images_block_deserializes_to_defaults() {
        let config: crate::config::EmbeddingConfig =
            serde_yaml::from_str("dimensions: 256").unwrap();
        assert_eq!(config.images, ImageEmbeddingConfig::default());
    }
}
