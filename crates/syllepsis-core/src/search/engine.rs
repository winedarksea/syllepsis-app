//! [`SearchEngine`] — the one object the app queries for retrieval, related notes, and
//! embedding diagnostics.
//!
//! It is built from a snapshot of the book's notes and their vectors, split in two:
//! - a [`SemanticCorpus`] (notes, vectors, id index), built eagerly, which is all related notes,
//!   diagnostics and vector ranking need;
//! - a [`LexicalIndex`] (document text, BM25), built on first text search, so the related
//!   carousel and diagnostics never pay for it.
//!
//! A query runs exact, BM25 and vector retrieval and fuses the rankings with RRF (see
//! [`super::rrf`]). The app caches one engine per open book (`app::search_cache`) and persists
//! its snapshot into `_derived/search.sqlite` for FTS5 ranking.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::config::{Config, SearchConfig};
use crate::embeddings::note::{embed_notes, NoteVectors};
use crate::embeddings::provider::EmbeddingProvider;
use crate::model::Note;
use crate::search::exact::match_exact_lowered;
use crate::search::filter::SearchFilter;
use crate::search::lexical_index::LexicalIndex;
use crate::search::results::{
    FacetCount, RelatedNote, SearchHit, SearchRankingSignals, SearchResults,
};
use crate::search::rrf::reciprocal_rank_fusion;
use crate::search::semantic_corpus::SemanticCorpus;
use crate::search::snippet::snippet;

pub struct SearchEngine {
    corpus: SemanticCorpus,
    lexical: OnceLock<LexicalIndex>,
    provider: Box<dyn EmbeddingProvider + Send + Sync>,
    search_cfg: SearchConfig,
}

impl SearchEngine {
    /// Embed `notes` with `provider`. The provider embeds both the corpus now and queries later,
    /// so the same vector space is used throughout.
    pub fn build(
        notes: Vec<Note>,
        provider: Box<dyn EmbeddingProvider + Send + Sync>,
        config: &Config,
    ) -> SearchEngine {
        let vectors = embed_notes(provider.as_ref(), &notes, &config.embedding);
        SearchEngine {
            corpus: SemanticCorpus::new(notes, vectors),
            lexical: OnceLock::new(),
            provider,
            search_cfg: config.search.clone(),
        }
    }

    /// Build from canonical vectors loaded from synced sidecars. No corpus inference occurs.
    pub fn build_from_vectors(
        notes: Vec<Note>,
        vectors: Vec<NoteVectors>,
        config: &Config,
    ) -> SearchEngine {
        SearchEngine {
            corpus: SemanticCorpus::new(notes, vectors),
            lexical: OnceLock::new(),
            provider: Box::new(crate::embeddings::HashingEmbedder::new(0)),
            search_cfg: config.search.clone(),
        }
    }

    /// Run exact + BM25 + vector retrieval, fuse with RRF, and return hits plus category facets.
    /// `category_filter` (if non-empty) keeps only hits in one of those categories; the facet
    /// counts always reflect the unfiltered matches so the UI can show every available facet.
    pub fn search(&self, query: &str, category_filter: &[String]) -> SearchResults {
        let query_embedding = self.query_embedding(query);
        self.search_with_query_embedding(query, category_filter, Some(&query_embedding))
    }

    pub fn search_with_query_embedding(
        &self,
        query: &str,
        category_filter: &[String],
        query_embedding: Option<&crate::embeddings::Embedding>,
    ) -> SearchResults {
        let lexical = self.lexical();
        let exact = ids_only(match_exact_lowered(lexical.documents_lower(), query));
        let bm25 = ids_only(lexical.bm25().score(query, &self.search_cfg));
        let vector_scored: Vec<(usize, f32)> = query_embedding
            .map(|embedding| self.vector_ranking_embedding(embedding))
            .unwrap_or_default();
        let vector: Vec<usize> = vector_scored.iter().map(|(i, _)| *i).collect();
        let vector_cosines: HashMap<usize, f32> = vector_scored.into_iter().collect();

        let exact_ranks = rank_map(&exact);
        let bm25_ranks = rank_map(&bm25);
        let vector_ranks = rank_map(&vector);

        let fused = reciprocal_rank_fusion(&[exact, bm25, vector], &self.search_cfg);

        let facets = self.facet_counts(fused.iter().map(|(idx, _)| *idx));

        let hits: Vec<SearchHit> = fused
            .into_iter()
            .filter(|(idx, _)| self.passes_category_slice(*idx, category_filter))
            .take(self.search_cfg.result_limit)
            .map(|(idx, score)| {
                let ranking_signals = ranking_signals(
                    idx,
                    score,
                    &exact_ranks,
                    &bm25_ranks,
                    &vector_ranks,
                    self.search_cfg.rrf_k,
                    &vector_cosines,
                );
                self.hit(idx, score, query, ranking_signals)
            })
            .collect();

        SearchResults { hits, facets }
    }

    pub fn notes(&self) -> &[Note] {
        self.corpus.notes()
    }

    /// Builds the lexical index on first call.
    pub fn documents(&self) -> &[String] {
        self.lexical().documents()
    }

    /// Builds the lexical index on first call.
    pub fn documents_lower(&self) -> &[String] {
        self.lexical().documents_lower()
    }

    pub fn vectors(&self) -> &[NoteVectors] {
        self.corpus.vectors()
    }

    /// Notes, vectors (passages included) and the id index, without the lexical side.
    pub fn semantic_corpus(&self) -> &SemanticCorpus {
        &self.corpus
    }

    pub fn search_config(&self) -> &SearchConfig {
        &self.search_cfg
    }

    pub fn query_embedding(&self, query: &str) -> crate::embeddings::Embedding {
        self.provider.embed_query(query)
    }

    pub fn search_hit_for_index(
        &self,
        idx: usize,
        score: f32,
        query: &str,
        ranking_signals: SearchRankingSignals,
    ) -> SearchHit {
        self.hit(idx, score, query, ranking_signals)
    }

    /// Backward-compat category-only filter used by callers that don't have a full SearchFilter.
    pub fn passes_category_filter(&self, idx: usize, filter: &[String]) -> bool {
        self.passes_category_slice(idx, filter)
    }

    /// Full structured filter predicate — used by `SqliteSearchIndex::search`.
    pub fn passes_filter(&self, idx: usize, filter: &SearchFilter) -> bool {
        let note = &self.notes()[idx];

        if !filter.categories.is_empty()
            && !note
                .categories
                .iter()
                .any(|c| filter.categories.contains(c))
        {
            return false;
        }
        if let Some(after) = filter.updated_after {
            if note.metadata.dates.updated < after {
                return false;
            }
        }
        let body_len = note.body.chars().count();
        if filter.min_body_len.is_some_and(|min| body_len < min) {
            return false;
        }
        if filter.max_body_len.is_some_and(|max| body_len > max) {
            return false;
        }
        if !filter.object_types.is_empty() && !filter.object_types.contains(&note.object_type) {
            return false;
        }
        if !filter.classifications.is_empty()
            && !filter
                .classifications
                .contains(&note.metadata.classification.kind)
        {
            return false;
        }
        if filter.starred_only && !note.metadata.classification.starred {
            return false;
        }
        true
    }

    pub fn facet_counts_for_indices(
        &self,
        indices: impl Iterator<Item = usize>,
    ) -> Vec<FacetCount> {
        self.facet_counts(indices)
    }

    /// The related carousel for `note_id` (see [`SemanticCorpus::related`]). Never touches the
    /// lexical index.
    pub fn related(&self, note_id: &str) -> Vec<RelatedNote> {
        self.corpus.related(note_id, &self.search_cfg)
    }

    /// Vector ranking against an embedded query. The query goes through
    /// [`embed_query`](EmbeddingProvider::embed_query) so an asymmetric model applies its
    /// retrieval-instruction prefix; the corpus was embedded with plain `embed`.
    pub(super) fn vector_ranking_embedding(
        &self,
        query_embedding: &crate::embeddings::Embedding,
    ) -> Vec<(usize, f32)> {
        self.corpus.vector_ranking(query_embedding)
    }

    /// The document text and BM25 index, built on first use (see [`LexicalIndex`]).
    fn lexical(&self) -> &LexicalIndex {
        self.lexical
            .get_or_init(|| LexicalIndex::build(self.corpus.notes()))
    }

    #[cfg(test)]
    pub(crate) fn lexical_index_state(&self) -> (bool, bool) {
        let lexical = self.lexical.get();
        (
            lexical.is_some(),
            lexical.is_some_and(LexicalIndex::bm25_is_built),
        )
    }

    fn passes_category_slice(&self, idx: usize, filter: &[String]) -> bool {
        filter.is_empty()
            || self.notes()[idx]
                .categories
                .iter()
                .any(|c| filter.contains(c))
    }

    fn facet_counts(&self, indices: impl Iterator<Item = usize>) -> Vec<FacetCount> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for idx in indices {
            for cat in &self.notes()[idx].categories {
                match counts.get_mut(cat.as_str()) {
                    Some(count) => *count += 1,
                    None => {
                        counts.insert(cat.clone(), 1);
                    }
                }
            }
        }
        let mut facets: Vec<FacetCount> = counts
            .into_iter()
            .map(|(category, count)| FacetCount { category, count })
            .collect();
        // Most populous first; name breaks ties (BTreeMap already gives name order).
        facets.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.category.cmp(&b.category))
        });
        facets
    }

    fn hit(
        &self,
        idx: usize,
        score: f32,
        query: &str,
        ranking_signals: SearchRankingSignals,
    ) -> SearchHit {
        let note = &self.notes()[idx];
        SearchHit {
            note_id: note.id.to_string(),
            title: note.title.clone(),
            summary: note.summary.clone(),
            snippet: snippet(&note.body, query),
            categories: note.categories.clone(),
            score,
            ranking_signals,
            object_type: note.object_type,
            classification: note.metadata.classification.kind,
            updated: note.metadata.dates.updated,
            starred: note.metadata.classification.starred,
            body_len: note.body.chars().count(),
            status: note.metadata.status,
            archived: note.metadata.lifecycle.archived,
            marked_for_deletion_at: note.metadata.lifecycle.marked_for_deletion_at,
        }
    }
}

fn rank_map(indices: &[usize]) -> HashMap<usize, usize> {
    indices
        .iter()
        .enumerate()
        .map(|(rank, idx)| (*idx, rank))
        .collect()
}

fn ranking_signals(
    note_index: usize,
    total: f32,
    exact_ranks: &HashMap<usize, usize>,
    bm25_ranks: &HashMap<usize, usize>,
    vector_ranks: &HashMap<usize, usize>,
    rrf_k: f32,
    vector_cosines: &HashMap<usize, f32>,
) -> SearchRankingSignals {
    let exact = exact_ranks
        .get(&note_index)
        .map(|rank| 1.0 / (rrf_k + *rank as f32 + 1.0))
        .unwrap_or(0.0);
    let bm25 = bm25_ranks
        .get(&note_index)
        .map(|rank| 1.0 / (rrf_k + *rank as f32 + 1.0))
        .unwrap_or(0.0);
    let vector = vector_ranks
        .get(&note_index)
        .map(|rank| 1.0 / (rrf_k + *rank as f32 + 1.0))
        .unwrap_or(0.0);
    let vector_similarity = vector_cosines.get(&note_index).copied().unwrap_or(0.0);
    SearchRankingSignals {
        exact,
        bm25,
        vector,
        total,
        vector_similarity,
    }
}

/// Drop the scores, keeping just the ranked document indices for RRF.
fn ids_only(ranked: Vec<(usize, f32)>) -> Vec<usize> {
    ranked.into_iter().map(|(idx, _)| idx).collect()
}

#[path = "engine_diagnostics.rs"]
mod diagnostics;

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "engine_tests_regressions.rs"]
mod regression_tests;
