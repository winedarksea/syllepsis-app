//! Tuning for the embedding-driven graph modes (Pillars, Communities, Density).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::{require_lower_bound_not_above_upper, sanitize_bound_pair, sanitize_within};
use crate::config::validation::{require_within, ConfigValidationError};

/// The `*_default_umap_neighbors` values apply only in manual mode when the request leaves
/// `umap_neighbors` at zero; automatic mode scales neighbours with corpus size. Every resolved
/// neighbour count, k-means k and HDBSCAN size is clamped to its min/max pair here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GraphSemanticLayoutConfig {
    /// Pillars wants broad themes, so UMAP sees a wide neighbourhood.
    pub pillars_default_umap_neighbors: usize,
    /// Communities wants tight local groups, so a narrow neighbourhood.
    pub communities_default_umap_neighbors: usize,
    pub density_default_umap_neighbors: usize,
    /// UMAP needs at least two neighbours to build its graph.
    pub minimum_umap_neighbors: usize,
    /// Above this the exact kNN and UMAP cost grow with little layout change.
    pub maximum_umap_neighbors: usize,
    /// UMAP optimisation epochs: enough to settle a few-thousand-note layout interactively.
    pub umap_epochs: usize,
    pub minimum_kmeans_clusters: usize,
    /// More pillars than this stop reading as themes.
    pub maximum_kmeans_clusters: usize,
    pub minimum_hdbscan_cluster_size: usize,
    pub maximum_hdbscan_cluster_size: usize,
    /// In automatic mode, a corpus at least this large whose Louvain result is one community is
    /// re-clustered with k-means so "Communities" stays informative.
    pub louvain_kmeans_fallback_minimum_notes: usize,
    /// Louvain resolution bounds: below the minimum everything merges into one community, above
    /// the maximum every note becomes its own.
    pub minimum_louvain_resolution: f64,
    pub maximum_louvain_resolution: f64,
    /// Strongest semantic edges kept per note before pairs are deduplicated; bounds edge count
    /// (and render cost) on large books.
    pub maximum_semantic_edges_per_note: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphSemanticLayoutConfig {
    fn default() -> Self {
        GraphSemanticLayoutConfig {
            pillars_default_umap_neighbors: 50,
            communities_default_umap_neighbors: 8,
            density_default_umap_neighbors: 15,
            minimum_umap_neighbors: 2,
            maximum_umap_neighbors: 100,
            umap_epochs: 250,
            minimum_kmeans_clusters: 2,
            maximum_kmeans_clusters: 12,
            minimum_hdbscan_cluster_size: 2,
            maximum_hdbscan_cluster_size: 50,
            louvain_kmeans_fallback_minimum_notes: 4,
            minimum_louvain_resolution: 0.25,
            maximum_louvain_resolution: 2.0,
            maximum_semantic_edges_per_note: 30,
            extra: BTreeMap::new(),
        }
    }
}

impl GraphSemanticLayoutConfig {
    pub const UMAP_NEIGHBORS_RANGE: RangeInclusive<usize> = 2..=500;
    /// Zero epochs would return the initial circle unchanged.
    pub const UMAP_EPOCHS_RANGE: RangeInclusive<usize> = 1..=10_000;
    pub const KMEANS_CLUSTERS_RANGE: RangeInclusive<usize> = 1..=100;
    /// HDBSCAN rejects a minimum cluster size below two.
    pub const HDBSCAN_CLUSTER_SIZE_RANGE: RangeInclusive<usize> = 2..=10_000;
    pub const LOUVAIN_FALLBACK_MINIMUM_NOTES_RANGE: RangeInclusive<usize> = 2..=10_000;
    pub const SEMANTIC_EDGES_PER_NOTE_RANGE: RangeInclusive<usize> = 1..=1_000;
    /// Louvain needs a positive resolution.
    pub const LOUVAIN_RESOLUTION_RANGE: RangeInclusive<f64> = 0.01..=100.0;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        for (setting, value) in [
            (
                "graph.semantic_layout.pillars_default_umap_neighbors",
                self.pillars_default_umap_neighbors,
            ),
            (
                "graph.semantic_layout.communities_default_umap_neighbors",
                self.communities_default_umap_neighbors,
            ),
            (
                "graph.semantic_layout.density_default_umap_neighbors",
                self.density_default_umap_neighbors,
            ),
            (
                "graph.semantic_layout.maximum_umap_neighbors",
                self.maximum_umap_neighbors,
            ),
        ] {
            require_within(setting, value, &Self::UMAP_NEIGHBORS_RANGE)?;
        }
        require_lower_bound_not_above_upper(
            "graph.semantic_layout.minimum_umap_neighbors",
            self.minimum_umap_neighbors,
            &Self::UMAP_NEIGHBORS_RANGE,
            self.maximum_umap_neighbors,
        )?;
        require_within(
            "graph.semantic_layout.umap_epochs",
            self.umap_epochs,
            &Self::UMAP_EPOCHS_RANGE,
        )?;
        require_within(
            "graph.semantic_layout.maximum_kmeans_clusters",
            self.maximum_kmeans_clusters,
            &Self::KMEANS_CLUSTERS_RANGE,
        )?;
        require_lower_bound_not_above_upper(
            "graph.semantic_layout.minimum_kmeans_clusters",
            self.minimum_kmeans_clusters,
            &Self::KMEANS_CLUSTERS_RANGE,
            self.maximum_kmeans_clusters,
        )?;
        require_within(
            "graph.semantic_layout.maximum_hdbscan_cluster_size",
            self.maximum_hdbscan_cluster_size,
            &Self::HDBSCAN_CLUSTER_SIZE_RANGE,
        )?;
        require_lower_bound_not_above_upper(
            "graph.semantic_layout.minimum_hdbscan_cluster_size",
            self.minimum_hdbscan_cluster_size,
            &Self::HDBSCAN_CLUSTER_SIZE_RANGE,
            self.maximum_hdbscan_cluster_size,
        )?;
        require_within(
            "graph.semantic_layout.louvain_kmeans_fallback_minimum_notes",
            self.louvain_kmeans_fallback_minimum_notes,
            &Self::LOUVAIN_FALLBACK_MINIMUM_NOTES_RANGE,
        )?;
        require_within(
            "graph.semantic_layout.maximum_louvain_resolution",
            self.maximum_louvain_resolution,
            &Self::LOUVAIN_RESOLUTION_RANGE,
        )?;
        require_lower_bound_not_above_upper(
            "graph.semantic_layout.minimum_louvain_resolution",
            self.minimum_louvain_resolution,
            &Self::LOUVAIN_RESOLUTION_RANGE,
            self.maximum_louvain_resolution,
        )?;
        require_within(
            "graph.semantic_layout.maximum_semantic_edges_per_note",
            self.maximum_semantic_edges_per_note,
            &Self::SEMANTIC_EDGES_PER_NOTE_RANGE,
        )
    }

    /// See `GraphConfig::sanitized`.
    pub(super) fn sanitize(&mut self) {
        let defaults = Self::default();
        sanitize_within(
            &mut self.pillars_default_umap_neighbors,
            &Self::UMAP_NEIGHBORS_RANGE,
            defaults.pillars_default_umap_neighbors,
        );
        sanitize_within(
            &mut self.communities_default_umap_neighbors,
            &Self::UMAP_NEIGHBORS_RANGE,
            defaults.communities_default_umap_neighbors,
        );
        sanitize_within(
            &mut self.density_default_umap_neighbors,
            &Self::UMAP_NEIGHBORS_RANGE,
            defaults.density_default_umap_neighbors,
        );
        sanitize_bound_pair(
            &mut self.minimum_umap_neighbors,
            &mut self.maximum_umap_neighbors,
            &Self::UMAP_NEIGHBORS_RANGE,
            (
                defaults.minimum_umap_neighbors,
                defaults.maximum_umap_neighbors,
            ),
        );
        sanitize_within(
            &mut self.umap_epochs,
            &Self::UMAP_EPOCHS_RANGE,
            defaults.umap_epochs,
        );
        sanitize_bound_pair(
            &mut self.minimum_kmeans_clusters,
            &mut self.maximum_kmeans_clusters,
            &Self::KMEANS_CLUSTERS_RANGE,
            (
                defaults.minimum_kmeans_clusters,
                defaults.maximum_kmeans_clusters,
            ),
        );
        sanitize_bound_pair(
            &mut self.minimum_hdbscan_cluster_size,
            &mut self.maximum_hdbscan_cluster_size,
            &Self::HDBSCAN_CLUSTER_SIZE_RANGE,
            (
                defaults.minimum_hdbscan_cluster_size,
                defaults.maximum_hdbscan_cluster_size,
            ),
        );
        sanitize_within(
            &mut self.louvain_kmeans_fallback_minimum_notes,
            &Self::LOUVAIN_FALLBACK_MINIMUM_NOTES_RANGE,
            defaults.louvain_kmeans_fallback_minimum_notes,
        );
        sanitize_bound_pair(
            &mut self.minimum_louvain_resolution,
            &mut self.maximum_louvain_resolution,
            &Self::LOUVAIN_RESOLUTION_RANGE,
            (
                defaults.minimum_louvain_resolution,
                defaults.maximum_louvain_resolution,
            ),
        );
        sanitize_within(
            &mut self.maximum_semantic_edges_per_note,
            &Self::SEMANTIC_EDGES_PER_NOTE_RANGE,
            defaults.maximum_semantic_edges_per_note,
        );
    }

    // The clamp helpers below require ordered bounds, which a validated or `sanitized()`
    // config guarantees (the graph corpus always holds a sanitized one).

    /// Clamp a requested UMAP neighbour count into the configured bounds.
    pub fn clamp_umap_neighbors(&self, requested_neighbors: usize) -> usize {
        requested_neighbors.clamp(self.minimum_umap_neighbors, self.maximum_umap_neighbors)
    }

    /// Clamp a requested k-means k into the configured bounds.
    pub fn clamp_kmeans_clusters(&self, requested_clusters: usize) -> usize {
        requested_clusters.clamp(self.minimum_kmeans_clusters, self.maximum_kmeans_clusters)
    }

    /// Clamp a requested HDBSCAN minimum cluster size into the configured bounds.
    pub fn clamp_hdbscan_cluster_size(&self, requested_size: usize) -> usize {
        requested_size.clamp(
            self.minimum_hdbscan_cluster_size,
            self.maximum_hdbscan_cluster_size,
        )
    }

    /// Clamp a requested Louvain resolution into the configured bounds.
    pub fn clamp_louvain_resolution(&self, requested_resolution: f64) -> f64 {
        requested_resolution.clamp(
            self.minimum_louvain_resolution,
            self.maximum_louvain_resolution,
        )
    }
}
