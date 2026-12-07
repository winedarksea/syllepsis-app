//! Graph view settings.
//!
//! Every field here shapes the computed layout, so the whole `GraphConfig` is hashed into the
//! graph corpus fingerprint (`graph_analysis::corpus`): changing any of it rebuilds the corpus and
//! drops cached layouts.

mod semantic_layout;
mod timeline_layout;
mod unembedded_placement;

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

pub use semantic_layout::GraphSemanticLayoutConfig;
pub use timeline_layout::GraphTimelineLayoutConfig;
pub use unembedded_placement::GraphUnembeddedPlacementConfig;

use super::validation::{require_within, ConfigValidationError};

/// When the graph trusts the embeddings enough to lay notes out by meaning, and the tuning of
/// each layout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphConfig {
    /// Share of embeddable notes (with text, allowed search artifacts) that must have a fresh
    /// vector for the semantic modes to lay out by embedding; below it they fall back to the
    /// category layout. Below 1.0 so one note awaiting re-embedding after an edit does not flip
    /// the whole graph; the unembedded notes are placed beside their category peers.
    pub minimum_embedded_fraction: f32,
    /// UMAP, clustering and semantic-edge limits for the Pillars, Communities and Density modes.
    pub semantic_layout: GraphSemanticLayoutConfig,
    /// Axis padding, focus framing and column/lane geometry for the Timeline mode.
    pub timeline_layout: GraphTimelineLayoutConfig,
    /// Where notes without a fresh vector sit inside a semantic layout.
    pub unembedded_note_placement: GraphUnembeddedPlacementConfig,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphConfig {
    fn default() -> Self {
        GraphConfig {
            minimum_embedded_fraction: 0.9,
            semantic_layout: GraphSemanticLayoutConfig::default(),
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
        self.timeline_layout.validate()?;
        self.unembedded_note_placement.validate()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_graph_config_passes_validation() {
        GraphConfig::default().validate().unwrap();
    }

    #[test]
    fn reversed_clamp_bounds_are_refused_because_clamp_would_panic() {
        let mut graph = GraphConfig::default();
        graph.semantic_layout.minimum_umap_neighbors = 60;
        graph.semantic_layout.maximum_umap_neighbors = 40;
        match graph.validate() {
            Err(ConfigValidationError::OutOfRange { setting, .. }) => {
                assert_eq!(setting, "graph.semantic_layout.minimum_umap_neighbors")
            }
            other => panic!("expected reversed neighbour bounds to be refused, got {other:?}"),
        }

        let mut graph = GraphConfig::default();
        graph.semantic_layout.minimum_kmeans_clusters = 13;
        assert!(graph.validate().is_err());

        let mut graph = GraphConfig::default();
        graph.timeline_layout.column_top_y = 0.99;
        assert!(graph.validate().is_err());
    }

    #[test]
    fn zero_lane_gap_divisor_is_refused_because_it_divides_the_axis_span() {
        let mut graph = GraphConfig::default();
        graph.timeline_layout.minimum_lane_gap_axis_divisor = 0;
        assert!(graph.validate().is_err());
    }

    #[test]
    fn graph_sub_sections_round_trip_through_yaml_with_partial_input() {
        let parsed: GraphConfig =
            serde_yaml::from_str("semantic_layout:\n  umap_epochs: 400\n").unwrap();
        assert_eq!(parsed.semantic_layout.umap_epochs, 400);
        assert_eq!(
            parsed.semantic_layout.maximum_semantic_edges_per_note,
            GraphSemanticLayoutConfig::default().maximum_semantic_edges_per_note
        );
        assert_eq!(
            parsed.timeline_layout.maximum_axis_ticks,
            GraphTimelineLayoutConfig::default().maximum_axis_ticks
        );
    }
}
