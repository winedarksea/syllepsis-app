//! The embedding-driven modes (Pillars, Communities, Density) and the Kanban list.

use std::collections::HashSet;

use super::algorithms::{
    cosine_distance_matrix, deterministic_kmeans, hdbscan_labels, louvain_labels, umap_layout,
};
use super::coverage::place_unembedded_notes;
use super::edges::{prior_edges, semantic_edges};
use super::layout::{
    automatic_minimum_cluster_size, automatic_neighbor_count, automatic_theme_count,
    ensure_useful_cluster_layout,
};
use super::nodes::{cluster_descriptions, graph_analysis_node, GraphAnalysisNodeInputs};
use super::{
    GraphAnalysisRequest, GraphAnalysisResult, GraphAnalysisSummary, GraphMode,
    GraphProviderMetadata, SemanticGraphCorpus,
};
use crate::embeddings::Embedding;
use crate::error::CoreResult;

/// Positions, cluster labels and outlier flags for the embedded notes, in embedded order.
type EmbeddedLayout = (Vec<(f32, f32)>, Vec<Option<usize>>, Vec<bool>);

impl SemanticGraphCorpus {
    pub(super) fn semantic_analysis(
        &self,
        request: &GraphAnalysisRequest,
    ) -> CoreResult<GraphAnalysisResult> {
        if !self
            .embedding_coverage
            .supports_semantic_layout(self.graph_config.minimum_embedded_fraction)
        {
            return Ok(self.embedding_coverage_fallback(request.mode));
        }
        let embedded_vectors = self.embedded_vectors();
        let embedded_count = embedded_vectors.len();
        let (positions, embedded_cluster_labels, embedded_outliers) =
            self.embedded_layout(request, &embedded_vectors)?;

        let mut full_positions = vec![(0.0, 0.0); self.notes.len()];
        let mut full_labels = vec![None; self.notes.len()];
        let mut full_outliers = vec![false; self.notes.len()];
        for (embedded_index, note_index) in self.embedded_note_indices.iter().enumerate() {
            full_positions[*note_index] = positions[embedded_index];
            full_labels[*note_index] = embedded_cluster_labels[embedded_index];
            full_outliers[*note_index] = embedded_outliers[embedded_index];
        }
        place_unembedded_notes(
            &mut full_positions,
            &self.notes,
            &self.embedded_note_indices,
            &self.graph_config.unembedded_note_placement,
        );

        let clusters = cluster_descriptions(
            request.mode,
            &self.notes,
            &full_labels,
            &self.category_display_names,
        );
        let semantic_edges = semantic_edges(
            &self.notes,
            &self.centroids,
            &self.embedded_note_indices,
            self.graph_config
                .semantic_layout
                .maximum_semantic_edges_per_note,
        );
        let prior_edges = prior_edges(&self.notes);
        let nodes = self
            .notes
            .iter()
            .enumerate()
            .map(|(index, note)| {
                graph_analysis_node(GraphAnalysisNodeInputs {
                    note,
                    x: full_positions[index].0,
                    y: full_positions[index].1,
                    cluster_id: full_labels[index],
                    outlier: full_outliers[index],
                    no_semantic_signal: self.note_has_no_semantic_signal(index),
                    timeline_date: None,
                    timeline_range: None,
                })
            })
            .collect();
        let outlier_count = full_outliers.iter().filter(|outlier| **outlier).count();
        let no_signal_count = self.notes.len() - embedded_count;
        Ok(GraphAnalysisResult {
            mode: request.mode,
            nodes,
            clusters: clusters.clone(),
            semantic_edges: semantic_edges.clone(),
            prior_edges,
            provider: GraphProviderMetadata {
                id: self.provider_id.clone(),
                semantic: self.provider_is_semantic(),
            },
            summary: GraphAnalysisSummary {
                note_count: self.notes.len(),
                embedded_note_count: embedded_count,
                cluster_count: clusters.len(),
                outlier_count,
                no_signal_count,
                semantic_edge_candidate_count: semantic_edges.len(),
            },
            timeline: None,
        })
    }

    /// UMAP neighbours for the request: automatic mode scales with corpus size, manual mode uses
    /// the request's value or (when zero) the mode's configured default.
    fn resolved_umap_neighbors(
        &self,
        request: &GraphAnalysisRequest,
        embedded_count: usize,
    ) -> usize {
        let semantic_layout = &self.graph_config.semantic_layout;
        let default_neighbors = match request.mode {
            GraphMode::Pillars => semantic_layout.pillars_default_umap_neighbors,
            GraphMode::Communities => semantic_layout.communities_default_umap_neighbors,
            GraphMode::Density => semantic_layout.density_default_umap_neighbors,
            GraphMode::Categories | GraphMode::Timeline | GraphMode::Kanban => {
                request.umap_neighbors
            }
        };
        let requested_neighbors = if request.automatic_cluster_defaults {
            automatic_neighbor_count(
                request.mode,
                embedded_count,
                &self.graph_config.automatic_layout,
            )
        } else if request.umap_neighbors == 0 {
            default_neighbors
        } else {
            request.umap_neighbors
        };
        semantic_layout.clamp_umap_neighbors(requested_neighbors)
    }

    fn embedded_layout(
        &self,
        request: &GraphAnalysisRequest,
        embedded_vectors: &[Embedding],
    ) -> CoreResult<EmbeddedLayout> {
        let semantic_layout = &self.graph_config.semantic_layout;
        let embedded_count = embedded_vectors.len();
        let requested_neighbors = self.resolved_umap_neighbors(request, embedded_count);
        let umap_epochs = semantic_layout.umap_epochs;
        // Shared by every mode below: umap_layout always needs it, and Communities needs it again
        // for Louvain. Computing it once here avoids paying for it twice per graph render.
        let distances = cosine_distance_matrix(embedded_vectors);

        match request.mode {
            GraphMode::Pillars => {
                let positions = umap_layout(
                    embedded_vectors,
                    &distances,
                    requested_neighbors,
                    umap_epochs,
                )?;
                let requested_k = if request.automatic_cluster_defaults {
                    automatic_theme_count(embedded_count, &self.graph_config.automatic_layout)
                } else {
                    request.kmeans_k
                };
                let labels = deterministic_kmeans(
                    embedded_vectors,
                    semantic_layout
                        .clamp_kmeans_clusters(requested_k)
                        .min(embedded_count.max(1)),
                );
                let optional_labels: Vec<Option<usize>> =
                    labels.iter().copied().map(Some).collect();
                Ok((
                    ensure_useful_cluster_layout(
                        positions,
                        &optional_labels,
                        &self.graph_config.layout_geometry,
                    ),
                    optional_labels,
                    vec![false; embedded_count],
                ))
            }
            GraphMode::Communities => {
                let positions = umap_layout(
                    embedded_vectors,
                    &distances,
                    requested_neighbors,
                    umap_epochs,
                )?;
                let mut labels = louvain_labels(
                    &distances,
                    requested_neighbors,
                    semantic_layout.clamp_louvain_resolution(request.louvain_resolution),
                );
                if request.automatic_cluster_defaults
                    && embedded_count >= semantic_layout.louvain_kmeans_fallback_minimum_notes
                    && labels.iter().copied().collect::<HashSet<_>>().len() < 2
                {
                    // A fully connected small corpus can make Louvain's default resolution return
                    // one community. Preserve the embeddings-based result, but use deterministic
                    // k-means as the automatic presentation fallback so "Communities" remains
                    // informative. Manual mode always exposes the raw Louvain parameters.
                    labels = deterministic_kmeans(
                        embedded_vectors,
                        automatic_theme_count(embedded_count, &self.graph_config.automatic_layout),
                    );
                }
                let optional_labels: Vec<Option<usize>> =
                    labels.iter().copied().map(Some).collect();
                Ok((
                    ensure_useful_cluster_layout(
                        positions,
                        &optional_labels,
                        &self.graph_config.layout_geometry,
                    ),
                    optional_labels,
                    vec![false; embedded_count],
                ))
            }
            GraphMode::Density => {
                let positions = umap_layout(
                    embedded_vectors,
                    &distances,
                    requested_neighbors,
                    umap_epochs,
                )?;
                let minimum_cluster_size = if request.automatic_cluster_defaults {
                    automatic_minimum_cluster_size(
                        embedded_count,
                        &self.graph_config.automatic_layout,
                    )
                } else {
                    request.hdbscan_min_cluster_size
                };
                let labels = hdbscan_labels(
                    embedded_vectors,
                    semantic_layout.clamp_hdbscan_cluster_size(minimum_cluster_size),
                )?;
                let outliers = labels.iter().map(Option::is_none).collect();
                Ok((
                    ensure_useful_cluster_layout(
                        positions,
                        &labels,
                        &self.graph_config.layout_geometry,
                    ),
                    labels,
                    outliers,
                ))
            }
            GraphMode::Categories | GraphMode::Timeline | GraphMode::Kanban => {
                unreachable!("non-embedding modes are dispatched before the embedding pipeline")
            }
        }
    }

    pub(super) fn kanban_analysis(&self) -> GraphAnalysisResult {
        let nodes = self
            .notes
            .iter()
            .enumerate()
            .map(|(index, note)| {
                graph_analysis_node(GraphAnalysisNodeInputs {
                    note,
                    x: 0.0,
                    y: index as f32,
                    cluster_id: None,
                    outlier: false,
                    no_semantic_signal: self.note_has_no_semantic_signal(index),
                    timeline_date: None,
                    timeline_range: None,
                })
            })
            .collect();

        GraphAnalysisResult {
            mode: GraphMode::Kanban,
            nodes,
            clusters: Vec::new(),
            semantic_edges: Vec::new(),
            prior_edges: Vec::new(),
            provider: GraphProviderMetadata {
                id: self.provider_id.clone(),
                semantic: self.provider_is_semantic(),
            },
            summary: GraphAnalysisSummary {
                note_count: self.notes.len(),
                embedded_note_count: self.embedded_note_indices.len(),
                cluster_count: 0,
                outlier_count: 0,
                no_signal_count: self.notes.len() - self.embedded_note_indices.len(),
                semantic_edge_candidate_count: 0,
            },
            timeline: None,
        }
    }
}
