//! Retrieval: exact + BM25 + vector search fused with Reciprocal Rank Fusion, plus the
//! category facets, related-notes, and embedding diagnostics built on the same index.
//!
//! [`SearchEngine`] is the single entry point: a [`SemanticCorpus`] plus a lazily built
//! [`lexical_index`]. The other submodules are its independently testable pieces ([`bm25`],
//! [`exact`], [`rrf`]) and the embedding vectors come from
//! [`crate::embeddings`]. [`sqlite_index`] persists the same snapshot into `_derived/search.sqlite`
//! with FTS5 plus stored vectors for local-first indexing.

pub mod bm25;
pub mod category_privacy;
pub mod engine;
pub mod exact;
pub mod filter;
pub mod first_line;
pub(crate) mod hit_passages;
pub(crate) mod hybrid_fusion;
pub mod import_duplicates;
#[cfg(test)]
pub(crate) mod index_file_test_support;
pub mod lexical_index;
pub mod overlap;
pub mod overlap_context;
pub mod overlap_lsh;
pub mod overlap_scan;
#[cfg(test)]
pub(crate) mod overlap_test_support;
pub(crate) mod passage_quotes;
#[cfg(test)]
pub(crate) mod ranking_test_support;
pub(crate) mod rendered_text_blocks;
pub mod results;
pub mod rrf;
pub mod search_stage_timings;
pub mod semantic_corpus;
pub mod shingles;
pub mod snippet;
pub mod sqlite_index;
pub mod stopwords;
pub mod wording_difference;

pub use category_privacy::CategoryPrivacyFlags;
pub use engine::SearchEngine;
pub use filter::{NoteProvenanceFilter, SearchFilter};
pub use overlap::{OverlapCandidate, OverlapDirection, PassageMatch, PassageRange};
pub use overlap_scan::PairDirection;
pub use results::{
    passage_fingerprint, relevance_from_ranking_signals, AwaitingEmbeddingNote, BlindSpot, DuplicateKind, DuplicatePair,
    EmbeddingDiagnostics, FacetCount, PassageMatchKind, RelatedNote, SearchHit, SearchHitPassage,
    SearchRankingSignals, SearchResults,
};
pub use search_stage_timings::SearchStageTimings;
pub use semantic_corpus::SemanticCorpus;
pub use sqlite_index::{IndexSyncChanges, SqliteSearchIndex};

/// Whether a note's **own** flags allow derived search artifacts (index rows, embedding sidecars),
/// in any visibility mode. A locked note has only ciphertext and an excluded note has opted out of
/// search, so neither may leave plaintext-derived data behind. Visibility (archived/trash) is a
/// separate, per-query scope and does not affect this. Artifact writers and prunes must use
/// [`CategoryPrivacyFlags::note_may_have_search_artifacts`], which adds the category flags.
pub fn note_may_have_search_artifacts(note: &crate::model::Note) -> bool {
    !note.is_pin_locked() && !note.metadata.lifecycle.exclude_from_search
}

#[cfg(test)]
mod hybrid_ranking_tests;
