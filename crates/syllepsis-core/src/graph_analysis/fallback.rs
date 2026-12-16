//! Layouts that need no embeddings: the category layout (Categories mode, and the semantic modes
//! while too few notes are embedded) and the empty-corpus result.

use super::corpus::LEXICAL_HASHING_PROVIDER_ID;
use super::edges::{prior_edges, semantic_edges};
use super::layout::category_layout_for_notes;
use super::nodes::{cluster_descriptions, graph_analysis_node, GraphAnalysisNodeInputs};
use super::{
    GraphAnalysisResult, GraphAnalysisSummary, GraphMode, GraphProviderMetadata,
    SemanticGraphCorpus,
};

impl SemanticGraphCorpus {
    pub(super) fn embedding_coverage_fallback(&self, mode: GraphMode) -> GraphAnalysisResult {
        let (positions, labels, outliers) =
            category_layout_for_notes(&self.notes, &self.graph_config.layout_geometry);
        let clusters =
            cluster_descriptions(mode, &self.notes, &labels, &self.category_display_names);
        let nodes = self
            .notes
            .iter()
            .enumerate()
            .map(|(index, note)| {
                graph_analysis_node(GraphAnalysisNodeInputs {
                    note,
                    x: positions[index].0,
                    y: positions[index].1,
                    cluster_id: labels[index],
                    outlier: outliers[index],
                    no_semantic_signal: self.note_has_no_semantic_signal(index),
                    timeline_date: None,
                    timeline_range: None,
                })
            })
            .collect();
        let semantic_edges = semantic_edges(
            &self.notes,
            &self.centroids,
            &self.embedded_note_indices,
            self.graph_config
                .semantic_layout
                .maximum_semantic_edges_per_note,
        );
        GraphAnalysisResult {
            mode,
            nodes,
            clusters: clusters.clone(),
            semantic_edges: semantic_edges.clone(),
            prior_edges: prior_edges(&self.notes),
            link_edges: self.link_edges.clone(),
            provider: GraphProviderMetadata {
                id: self.provider_id.clone(),
                semantic: false,
            },
            summary: GraphAnalysisSummary {
                note_count: self.notes.len(),
                embedded_note_count: self.embedded_note_indices.len(),
                cluster_count: clusters.len(),
                outlier_count: 0,
                no_signal_count: self.notes.len() - self.embedded_note_indices.len(),
                semantic_edge_candidate_count: semantic_edges.len(),
            },
            timeline: None,
        }
    }
}

pub(super) fn empty_result(mode: GraphMode, provider_id: &str) -> GraphAnalysisResult {
    GraphAnalysisResult {
        mode,
        nodes: Vec::new(),
        clusters: Vec::new(),
        semantic_edges: Vec::new(),
        prior_edges: Vec::new(),
        link_edges: Vec::new(),
        provider: GraphProviderMetadata {
            id: provider_id.into(),
            semantic: provider_id != LEXICAL_HASHING_PROVIDER_ID,
        },
        summary: GraphAnalysisSummary {
            note_count: 0,
            embedded_note_count: 0,
            cluster_count: 0,
            outlier_count: 0,
            no_signal_count: 0,
            semantic_edge_candidate_count: 0,
        },
        timeline: None,
    }
}
