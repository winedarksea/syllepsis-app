//! Tuning for the embedding-driven graph modes (Pillars, Communities, Density).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::require_lower_bound_not_above_upper;
use crate::config::validation::{require_within, ConfigValidationError};

/// The `*_default_umap_neighbors` values apply only in manual mode when the request leaves
/// `umap_neighbors` at zero; automatic mode scales neighbours with corpus size. Every resolved
/// neighbour count, k-means k and HDBSCAN size is clamped to its min/max pair here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// Strongest semantic edges kept per note before pairs are deduplicated; bounds edge count
    /// (and render cost) on large books.
    pub maximum_semantic_edges_per_note: usize,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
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
            "graph.semantic_layout.maximum_semantic_edges_per_note",
            self.maximum_semantic_edges_per_note,
            &Self::SEMANTIC_EDGES_PER_NOTE_RANGE,
        )
    }

    /// Clamp a requested UMAP neighbour count into the configured bounds.
    pub fn clamp_umap_neighbors(&self, requested_neighbors: usize) -> usize {
        clamp_without_panicking(
            requested_neighbors,
            self.minimum_umap_neighbors,
            self.maximum_umap_neighbors,
        )
    }

    /// Clamp a requested k-means k into the configured bounds.
    pub fn clamp_kmeans_clusters(&self, requested_clusters: usize) -> usize {
        clamp_without_panicking(
            requested_clusters,
            self.minimum_kmeans_clusters,
            self.maximum_kmeans_clusters,
        )
    }

    /// Clamp a requested HDBSCAN minimum cluster size into the configured bounds.
    pub fn clamp_hdbscan_cluster_size(&self, requested_size: usize) -> usize {
        clamp_without_panicking(
            requested_size,
            self.minimum_hdbscan_cluster_size,
            self.maximum_hdbscan_cluster_size,
        )
    }
}

/// `_config.yaml` is not validated on book open, so a hand-edited reversed pair must not panic
/// the graph the way `Ord::clamp` would; the maximum wins. Identical to `clamp` for valid bounds.
fn clamp_without_panicking(value: usize, minimum: usize, maximum: usize) -> usize {
    value.max(minimum).min(maximum)
}
