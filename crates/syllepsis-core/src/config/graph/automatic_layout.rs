//! How automatic mode (`GraphAnalysisRequest::automatic_cluster_defaults`) sizes its parameters
//! from the number of embedded notes. Each count grows with the square root of the corpus so a
//! small book still splits into a few groups and a large one does not explode into many.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::{require_lower_bound_not_above_upper, sanitize_bound_pair, sanitize_within};
use crate::config::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GraphAutomaticLayoutConfig {
    /// UMAP neighbours per sqrt(note count), and the clamp, per mode. Pillars looks widest (broad
    /// themes); Communities and Density look closer (local groups).
    pub pillars_neighbors_per_sqrt_note: usize,
    pub pillars_minimum_neighbors: usize,
    pub pillars_maximum_neighbors: usize,
    pub communities_neighbors_per_sqrt_note: usize,
    pub communities_minimum_neighbors: usize,
    pub communities_maximum_neighbors: usize,
    pub density_neighbors_per_sqrt_note: usize,
    pub density_minimum_neighbors: usize,
    pub density_maximum_neighbors: usize,
    /// Theme (k-means) count is sqrt(note count / this), clamped below.
    pub notes_per_theme_divisor: f32,
    pub minimum_theme_count: usize,
    pub maximum_theme_count: usize,
    /// HDBSCAN minimum cluster size is sqrt(note count), clamped below.
    pub minimum_density_cluster_size: usize,
    pub maximum_density_cluster_size: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphAutomaticLayoutConfig {
    fn default() -> Self {
        GraphAutomaticLayoutConfig {
            pillars_neighbors_per_sqrt_note: 3,
            pillars_minimum_neighbors: 5,
            pillars_maximum_neighbors: 30,
            communities_neighbors_per_sqrt_note: 2,
            communities_minimum_neighbors: 4,
            communities_maximum_neighbors: 20,
            density_neighbors_per_sqrt_note: 2,
            density_minimum_neighbors: 5,
            density_maximum_neighbors: 25,
            notes_per_theme_divisor: 2.0,
            minimum_theme_count: 2,
            maximum_theme_count: 8,
            minimum_density_cluster_size: 3,
            maximum_density_cluster_size: 12,
            extra: BTreeMap::new(),
        }
    }
}

/// One mode's automatic neighbour rule: `(per sqrt note, minimum, maximum)`.
pub type AutomaticNeighborRule = (usize, usize, usize);

impl GraphAutomaticLayoutConfig {
    pub const NEIGHBORS_PER_SQRT_NOTE_RANGE: RangeInclusive<usize> = 1..=100;
    /// UMAP needs at least two neighbours.
    pub const NEIGHBORS_RANGE: RangeInclusive<usize> = 2..=500;
    pub const NOTES_PER_THEME_DIVISOR_RANGE: RangeInclusive<f32> = 0.1..=1_000.0;
    pub const THEME_COUNT_RANGE: RangeInclusive<usize> = 1..=100;
    /// HDBSCAN rejects a minimum cluster size below two.
    pub const DENSITY_CLUSTER_SIZE_RANGE: RangeInclusive<usize> = 2..=10_000;

    pub fn pillars_neighbor_rule(&self) -> AutomaticNeighborRule {
        (
            self.pillars_neighbors_per_sqrt_note,
            self.pillars_minimum_neighbors,
            self.pillars_maximum_neighbors,
        )
    }

    pub fn communities_neighbor_rule(&self) -> AutomaticNeighborRule {
        (
            self.communities_neighbors_per_sqrt_note,
            self.communities_minimum_neighbors,
            self.communities_maximum_neighbors,
        )
    }

    pub fn density_neighbor_rule(&self) -> AutomaticNeighborRule {
        (
            self.density_neighbors_per_sqrt_note,
            self.density_minimum_neighbors,
            self.density_maximum_neighbors,
        )
    }

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        for (setting_names, (per_sqrt_note, minimum, maximum)) in [
            (
                [
                    "graph.automatic_layout.pillars_neighbors_per_sqrt_note",
                    "graph.automatic_layout.pillars_minimum_neighbors",
                    "graph.automatic_layout.pillars_maximum_neighbors",
                ],
                self.pillars_neighbor_rule(),
            ),
            (
                [
                    "graph.automatic_layout.communities_neighbors_per_sqrt_note",
                    "graph.automatic_layout.communities_minimum_neighbors",
                    "graph.automatic_layout.communities_maximum_neighbors",
                ],
                self.communities_neighbor_rule(),
            ),
            (
                [
                    "graph.automatic_layout.density_neighbors_per_sqrt_note",
                    "graph.automatic_layout.density_minimum_neighbors",
                    "graph.automatic_layout.density_maximum_neighbors",
                ],
                self.density_neighbor_rule(),
            ),
        ] {
            let [per_sqrt_setting, minimum_setting, maximum_setting] = setting_names;
            require_within(
                per_sqrt_setting,
                per_sqrt_note,
                &Self::NEIGHBORS_PER_SQRT_NOTE_RANGE,
            )?;
            require_within(maximum_setting, maximum, &Self::NEIGHBORS_RANGE)?;
            require_lower_bound_not_above_upper(
                minimum_setting,
                minimum,
                &Self::NEIGHBORS_RANGE,
                maximum,
            )?;
        }
        require_within(
            "graph.automatic_layout.notes_per_theme_divisor",
            self.notes_per_theme_divisor,
            &Self::NOTES_PER_THEME_DIVISOR_RANGE,
        )?;
        require_within(
            "graph.automatic_layout.maximum_theme_count",
            self.maximum_theme_count,
            &Self::THEME_COUNT_RANGE,
        )?;
        require_lower_bound_not_above_upper(
            "graph.automatic_layout.minimum_theme_count",
            self.minimum_theme_count,
            &Self::THEME_COUNT_RANGE,
            self.maximum_theme_count,
        )?;
        require_within(
            "graph.automatic_layout.maximum_density_cluster_size",
            self.maximum_density_cluster_size,
            &Self::DENSITY_CLUSTER_SIZE_RANGE,
        )?;
        require_lower_bound_not_above_upper(
            "graph.automatic_layout.minimum_density_cluster_size",
            self.minimum_density_cluster_size,
            &Self::DENSITY_CLUSTER_SIZE_RANGE,
            self.maximum_density_cluster_size,
        )
    }

    /// See `GraphConfig::sanitized`.
    pub(super) fn sanitize(&mut self) {
        let defaults = Self::default();
        for (per_sqrt_note, minimum, maximum, default_rule) in [
            (
                &mut self.pillars_neighbors_per_sqrt_note,
                &mut self.pillars_minimum_neighbors,
                &mut self.pillars_maximum_neighbors,
                defaults.pillars_neighbor_rule(),
            ),
            (
                &mut self.communities_neighbors_per_sqrt_note,
                &mut self.communities_minimum_neighbors,
                &mut self.communities_maximum_neighbors,
                defaults.communities_neighbor_rule(),
            ),
            (
                &mut self.density_neighbors_per_sqrt_note,
                &mut self.density_minimum_neighbors,
                &mut self.density_maximum_neighbors,
                defaults.density_neighbor_rule(),
            ),
        ] {
            sanitize_within(
                per_sqrt_note,
                &Self::NEIGHBORS_PER_SQRT_NOTE_RANGE,
                default_rule.0,
            );
            sanitize_bound_pair(
                minimum,
                maximum,
                &Self::NEIGHBORS_RANGE,
                (default_rule.1, default_rule.2),
            );
        }
        sanitize_within(
            &mut self.notes_per_theme_divisor,
            &Self::NOTES_PER_THEME_DIVISOR_RANGE,
            defaults.notes_per_theme_divisor,
        );
        sanitize_bound_pair(
            &mut self.minimum_theme_count,
            &mut self.maximum_theme_count,
            &Self::THEME_COUNT_RANGE,
            (defaults.minimum_theme_count, defaults.maximum_theme_count),
        );
        sanitize_bound_pair(
            &mut self.minimum_density_cluster_size,
            &mut self.maximum_density_cluster_size,
            &Self::DENSITY_CLUSTER_SIZE_RANGE,
            (
                defaults.minimum_density_cluster_size,
                defaults.maximum_density_cluster_size,
            ),
        );
    }
}
