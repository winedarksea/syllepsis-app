//! Geometry of the category layout and of the cluster-island repair applied when UMAP output is
//! near-collinear (normalized 0..1 canvas, centre 0.5).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::sanitize_within;
use crate::config::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GraphLayoutGeometryConfig {
    /// Category groups sit on a ring of this radius around the centre.
    pub category_group_ring_radius: f32,
    /// Each group's members sit on a circle of this diameter around the group's point.
    pub category_member_circle_diameter: f32,
    /// A UMAP layout whose narrower axis spans less than this share of the wider one reads as a
    /// line and is replaced by cluster islands.
    pub minimum_useful_secondary_axis_ratio: f32,
    /// Cluster islands sit on a ring of this radius around the centre.
    pub cluster_island_ring_radius: f32,
    /// Each island's members sit within this radius of its point.
    pub cluster_island_member_radius: f32,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphLayoutGeometryConfig {
    fn default() -> Self {
        GraphLayoutGeometryConfig {
            category_group_ring_radius: 0.30,
            category_member_circle_diameter: 0.22,
            minimum_useful_secondary_axis_ratio: 0.08,
            cluster_island_ring_radius: 0.31,
            cluster_island_member_radius: 0.10,
            extra: BTreeMap::new(),
        }
    }
}

impl GraphLayoutGeometryConfig {
    pub const CANVAS_FRACTION_RANGE: RangeInclusive<f32> = 0.0..=1.0;

    fn named_values(&self) -> [(&'static str, f32); 5] {
        [
            (
                "graph.layout_geometry.category_group_ring_radius",
                self.category_group_ring_radius,
            ),
            (
                "graph.layout_geometry.category_member_circle_diameter",
                self.category_member_circle_diameter,
            ),
            (
                "graph.layout_geometry.minimum_useful_secondary_axis_ratio",
                self.minimum_useful_secondary_axis_ratio,
            ),
            (
                "graph.layout_geometry.cluster_island_ring_radius",
                self.cluster_island_ring_radius,
            ),
            (
                "graph.layout_geometry.cluster_island_member_radius",
                self.cluster_island_member_radius,
            ),
        ]
    }

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        for (setting, value) in self.named_values() {
            require_within(setting, value, &Self::CANVAS_FRACTION_RANGE)?;
        }
        Ok(())
    }

    /// See `GraphConfig::sanitized`.
    pub(super) fn sanitize(&mut self) {
        let defaults = Self::default();
        for (value, default) in [
            (
                &mut self.category_group_ring_radius,
                defaults.category_group_ring_radius,
            ),
            (
                &mut self.category_member_circle_diameter,
                defaults.category_member_circle_diameter,
            ),
            (
                &mut self.minimum_useful_secondary_axis_ratio,
                defaults.minimum_useful_secondary_axis_ratio,
            ),
            (
                &mut self.cluster_island_ring_radius,
                defaults.cluster_island_ring_radius,
            ),
            (
                &mut self.cluster_island_member_radius,
                defaults.cluster_island_member_radius,
            ),
        ] {
            sanitize_within(value, &Self::CANVAS_FRACTION_RANGE, default);
        }
    }
}
