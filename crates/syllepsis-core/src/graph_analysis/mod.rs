//! Graph view analysis: one corpus per book state (`corpus`), laid out per request by mode.
//!
//! - `modes`: embedding-driven Pillars / Communities / Density, plus Kanban.
//! - `fallback`: the category layout used when too few notes are embedded.
//! - `timeline`, `timeline_buckets`, `lanes`: the date-axis layout.
//! - `nodes`, `edges`: the result parts every mode shares.
//!
//! Tuning lives in `config::GraphConfig`, which the corpus snapshots and fingerprints.

mod algorithms;
mod corpus;
mod coverage;
mod edges;
mod fallback;
mod lanes;
mod layout;
mod modes;
mod nodes;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_category_privacy;
#[cfg(test)]
mod tests_embedding_coverage;
#[cfg(test)]
mod tests_graph_config;
#[cfg(test)]
mod tests_stale_vectors;
#[cfg(test)]
mod tests_timeline;
mod timeline;
mod timeline_buckets;
mod types;

use std::collections::HashMap;

use crate::config::GraphConfig;
use crate::embeddings::Embedding;
use crate::error::CoreResult;
use crate::model::Note;

pub use corpus::{corpus_fingerprint, current_corpus_fingerprint};
use coverage::GraphEmbeddingCoverage;
use fallback::empty_result;
// The test modules glob-import this module (`use super::*`), so the helpers they exercise are
// re-imported here rather than each test file reaching into the submodules.
pub use types::{
    GraphAnalysisNode, GraphAnalysisRequest, GraphAnalysisResult, GraphAnalysisSummary,
    GraphCluster, GraphMode, GraphPriorEdge, GraphProviderMetadata, GraphSemanticEdge,
    GraphTimelineMeta, GraphTimelineNodeDate, GraphTimelineNodeRange, GraphTimelineTick,
    TimelineColorBy, TimelineDateField, TimelineGranularity,
};
#[cfg(test)]
use {
    crate::model::Category,
    crate::storage::NoteStore,
    std::collections::HashSet,
    timeline_buckets::{
        floor_to_bucket, next_bucket, previous_bucket, resolve_granularity, MS_PER_DAY, MS_PER_HOUR,
    },
};

/// Everything the graph needs from one book state, built once per corpus fingerprint and reused
/// for every mode and parameter set until a note, embedding or graph setting changes.
#[derive(Debug, Clone)]
pub struct SemanticGraphCorpus {
    fingerprint: String,
    notes: Vec<Note>,
    /// Zero for a note without a fresh vector (see `corpus::build`).
    centroids: Vec<Embedding>,
    embedded_note_indices: Vec<usize>,
    category_display_names: HashMap<String, String>,
    provider_id: String,
    embedding_coverage: GraphEmbeddingCoverage,
    /// `book.config.graph.sanitized()`: the raw config is part of `fingerprint`, so this never goes
    /// stale, and sanitizing keeps a hand-edited `_config.yaml` from panicking or stalling a layout.
    graph_config: GraphConfig,
}

impl SemanticGraphCorpus {
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub fn analyze(&self, request: &GraphAnalysisRequest) -> CoreResult<GraphAnalysisResult> {
        if self.notes.is_empty() {
            return Ok(empty_result(request.mode, &self.provider_id));
        }
        match request.mode {
            GraphMode::Timeline => Ok(self.timeline_analysis(request)),
            GraphMode::Kanban => Ok(self.kanban_analysis()),
            GraphMode::Categories => Ok(self.embedding_coverage_fallback(GraphMode::Categories)),
            GraphMode::Pillars | GraphMode::Communities | GraphMode::Density => {
                self.semantic_analysis(request)
            }
        }
    }

    /// The fresh centroids, in `embedded_note_indices` order.
    fn embedded_vectors(&self) -> Vec<Embedding> {
        self.embedded_note_indices
            .iter()
            .map(|index| self.centroids[*index].clone())
            .collect()
    }

    fn note_has_no_semantic_signal(&self, note_index: usize) -> bool {
        self.centroids[note_index].magnitude() <= f32::EPSILON
    }

    /// A real embedding model, not the lexical hashing stand-in.
    fn provider_is_semantic(&self) -> bool {
        self.provider_id != corpus::LEXICAL_HASHING_PROVIDER_ID
    }
}
