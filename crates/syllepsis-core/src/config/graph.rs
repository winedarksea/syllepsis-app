//! Graph view settings.
//!
//! Every field here shapes the computed layout, so the whole `GraphConfig` is hashed into the
//! graph corpus fingerprint (`graph_analysis::corpus`): changing any of it rebuilds the corpus and
//! drops cached layouts.

mod automatic_layout;
mod layout_geometry;
mod semantic_layout;
#[cfg(test)]
mod tests;
mod timeline_layout;
mod unembedded_placement;

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

pub use automatic_layout::GraphAutomaticLayoutConfig;
pub use layout_geometry::GraphLayoutGeometryConfig;
pub use semantic_layout::GraphSemanticLayoutConfig;
pub use timeline_layout::GraphTimelineLayoutConfig;
pub use unembedded_placement::GraphUnembeddedPlacementConfig;

use super::validation::{require_within, ConfigValidationError};

/// When the graph trusts the embeddings enough to lay notes out by meaning, and the tuning of
/// each layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GraphConfig {
    /// Share of embeddable notes (with text, allowed search artifacts) that must have a fresh
    /// vector for the semantic modes to lay out by embedding; below it they fall back to the
    /// category layout. Below 1.0 so one note awaiting re-embedding after an edit does not flip
    /// the whole graph; the unembedded notes are placed beside their category peers.
    pub minimum_embedded_fraction: f32,
    /// UMAP, clustering and semantic-edge limits for the Pillars, Communities and Density modes.
    pub semantic_layout: GraphSemanticLayoutConfig,
    /// How automatic mode scales neighbours, theme count and cluster size with corpus size.
    pub automatic_layout: GraphAutomaticLayoutConfig,
    /// Category rings and the cluster-island repair for degenerate UMAP output.
    pub layout_geometry: GraphLayoutGeometryConfig,
    /// Axis padding, focus framing and column/lane geometry for the Timeline mode.
    pub timeline_layout: GraphTimelineLayoutConfig,
    /// Where notes without a fresh vector sit inside a semantic layout.
    pub unembedded_note_placement: GraphUnembeddedPlacementConfig,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphConfig {
    fn default() -> Self {
        GraphConfig {
            minimum_embedded_fraction: 0.9,
            semantic_layout: GraphSemanticLayoutConfig::default(),
            automatic_layout: GraphAutomaticLayoutConfig::default(),
            layout_geometry: GraphLayoutGeometryConfig::default(),
            timeline_layout: GraphTimelineLayoutConfig::default(),
            unembedded_note_placement: GraphUnembeddedPlacementConfig::default(),
            extra: BTreeMap::new(),
        }
    }
}

impl GraphConfig {
    pub const MINIMUM_EMBEDDED_FRACTION_RANGE: RangeInclusive<f32> = 0.0..=1.0;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        require_within(
            "graph.minimum_embedded_fraction",
            self.minimum_embedded_fraction,
            &Self::MINIMUM_EMBEDDED_FRACTION_RANGE,
        )?;
        self.semantic_layout.validate()?;
        self.automatic_layout.validate()?;
        self.layout_geometry.validate()?;
        self.timeline_layout.validate()?;
        self.unembedded_note_placement.validate()
    }

    /// A copy with every value forced into its accepted range and every min/max pair ordered.
    /// `_config.yaml` is not validated on book open, so the graph corpus builds from this: a
    /// hand-edited value can then neither panic a `clamp` or a division nor stall the layout
    /// (10^9 UMAP epochs or padding buckets). A valid config comes back unchanged.
    pub fn sanitized(&self) -> GraphConfig {
        let mut sanitized = self.clone();
        let defaults = GraphConfig::default();
        sanitize_within(
            &mut sanitized.minimum_embedded_fraction,
            &Self::MINIMUM_EMBEDDED_FRACTION_RANGE,
            defaults.minimum_embedded_fraction,
        );
        sanitized.semantic_layout.sanitize();
        sanitized.automatic_layout.sanitize();
        sanitized.layout_geometry.sanitize();
        sanitized.timeline_layout.sanitize();
        sanitized.unembedded_note_placement.sanitize();
        sanitized
    }
}

/// Clamp `value` into `accepted_range`; a value that compares with nothing (NaN) takes `default`.
fn sanitize_within<T: PartialOrd + Copy>(
    value: &mut T,
    accepted_range: &RangeInclusive<T>,
    default: T,
) {
    if *value < *accepted_range.start() {
        *value = *accepted_range.start();
    } else if *value > *accepted_range.end() {
        *value = *accepted_range.end();
    } else if !accepted_range.contains(value) {
        *value = default;
    }
}

/// Sanitize a min/max pair (each against `accepted_range`), then lower `lower` to `upper` when
/// they are reversed, matching what `require_lower_bound_not_above_upper` refuses.
fn sanitize_bound_pair<T: PartialOrd + Copy>(
    lower: &mut T,
    upper: &mut T,
    accepted_range: &RangeInclusive<T>,
    defaults: (T, T),
) {
    sanitize_within(lower, accepted_range, defaults.0);
    sanitize_within(upper, accepted_range, defaults.1);
    if *lower > *upper {
        *lower = *upper;
    }
}

/// A lower bound must not exceed its paired upper bound (`clamp` panics when it does). Reported
/// as out of range for the lower setting, with the upper setting's value as the maximum.
fn require_lower_bound_not_above_upper<T: PartialOrd + std::fmt::Display + Copy>(
    lower_setting: &'static str,
    lower_value: T,
    accepted_range: &RangeInclusive<T>,
    upper_value: T,
) -> Result<(), ConfigValidationError> {
    require_within(
        lower_setting,
        lower_value,
        &(*accepted_range.start()..=upper_value),
    )
}
