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

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use crate::config::{Config, SearchConfig};
use crate::embeddings::note::{embed_notes, NoteVectors};
use crate::embeddings::provider::EmbeddingProvider;
use crate::model::Note;
use crate::search::exact::match_exact_lowered;
use crate::search::filter::SearchFilter;
use crate::search::first_line::first_plain_text_line;
use crate::search::hit_passages::hit_passages;
use crate::search::hybrid_fusion::fuse_hybrid_lanes;
use crate::search::lexical_index::{LexicalDocument, LexicalIndex};
use crate::search::results::{
    relevance_from_ranking_signals, FacetCount, RelatedNote, SearchHit, SearchRankingSignals,
    SearchResults,
};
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
        SearchEngine::from_corpus(SemanticCorpus::new(notes, vectors), config)
    }

    /// A successor of `previous` over shared notes and vectors (unchanged ones carried over by
    /// pointer). When `previous` had built its lexical index, the new one is built now from it,
    /// redoing the text work only for notes that are not the very same `Arc` as before.
    pub fn refreshed_from(
        previous: &SearchEngine,
        notes: Vec<Arc<Note>>,
        vectors: Vec<Arc<NoteVectors>>,
        config: &Config,
    ) -> SearchEngine {
        let engine = SearchEngine::from_corpus(SemanticCorpus::from_shared(notes, vectors), config);
        if let Some(previous_lexical) = previous.lexical.get() {
            let lexical =
                LexicalIndex::refreshed(previous_lexical, &previous.corpus, engine.corpus.notes());
            let _ = engine.lexical.set(lexical);
        }
        engine
    }

    fn from_corpus(corpus: SemanticCorpus, config: &Config) -> SearchEngine {
        SearchEngine {
            corpus,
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
        let exact = ids_only(match_exact_lowered(
            lexical
                .documents()
                .iter()
                .map(|document| document.text_lower()),
            query,
        ));
        let bm25 = ids_only(lexical.bm25().score(query, &self.search_cfg));
        let vector_scored: Vec<(usize, f32)> = query_embedding
            .map(|embedding| self.vector_ranking_embedding(embedding))
            .unwrap_or_default();

        let (fused, lane_ranks) = fuse_hybrid_lanes(exact, bm25, vector_scored, &self.search_cfg);

        let facets = self.facet_counts(fused.iter().map(|(idx, _)| *idx));

        let hits: Vec<SearchHit> = fused
            .into_iter()
            .filter(|(idx, _)| self.passes_category_slice(*idx, category_filter))
            .take(self.search_cfg.result_limit)
            .map(|(idx, score)| {
                let ranking_signals = lane_ranks.signals_for(idx, score);
                self.hit(idx, score, query, query_embedding, ranking_signals)
            })
            .collect();

        SearchResults { hits, facets }
    }

    pub fn notes(&self) -> &[Arc<Note>] {
        self.corpus.notes()
    }

    /// Each note's lexical document, parallel to [`notes`](Self::notes). Builds the lexical index
    /// on first call.
    pub fn lexical_documents(&self) -> &[Arc<LexicalDocument>] {
        self.lexical().documents()
    }

    pub fn vectors(&self) -> &[Arc<NoteVectors>] {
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
        query_embedding: Option<&crate::embeddings::Embedding>,
        ranking_signals: SearchRankingSignals,
    ) -> SearchHit {
        self.hit(idx, score, query, query_embedding, ranking_signals)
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
        filter.passes_provenance(&note.metadata.origin)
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
            let categories = &self.notes()[idx].categories;
            for (position, cat) in categories.iter().enumerate() {
                // A hand-edited or synced file can list a category twice: still one hit for it.
                if categories[..position].contains(cat) {
                    continue;
                }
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

    /// Shape one returned hit. Its passages are found here, so only returned hits pay for them.
    fn hit(
        &self,
        idx: usize,
        score: f32,
        query: &str,
        query_embedding: Option<&crate::embeddings::Embedding>,
        ranking_signals: SearchRankingSignals,
    ) -> SearchHit {
        let note = &self.notes()[idx];
        let passages = hit_passages(
            &note.body,
            query,
            self.corpus.passages_of(idx),
            query_embedding,
            self.search_cfg.max_passages_per_hit,
        );
        SearchHit {
            note_id: note.id.to_string(),
            title: note.title.clone(),
            summary: note.summary.clone(),
            snippet: snippet(&note.body, query),
            first_line: first_plain_text_line(&note.body),
            categories: note.categories.clone(),
            score,
            relevance: relevance_from_ranking_signals(&ranking_signals),
            ranking_signals,
            object_type: note.object_type,
            classification: note.metadata.classification.kind,
            updated: note.metadata.dates.updated,
            starred: note.metadata.classification.starred,
            body_len: note.body.chars().count(),
            status: note.metadata.status,
            archived: note.metadata.lifecycle.archived,
            marked_for_deletion_at: note.metadata.lifecycle.marked_for_deletion_at,
            passages,
            source: note.metadata.origin.source.clone(),
        }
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
