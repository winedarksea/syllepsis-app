//! Hybrid ranking regressions run against both the in-memory engine and the SQLite index, so the
//! two keyword lanes (BM25 and FTS5) and their shared fusion stay in agreement.

use crate::config::Config;
use crate::search::filter::SearchFilter;
use crate::search::overlap_test_support::test_note;
use crate::search::ranking_test_support::{fresh_vectors, unit_vector, vector_at_cosine};
use crate::search::results::SearchResults;
use crate::search::{SearchEngine, SqliteSearchIndex};

const TEST_VECTOR_DIMENSIONS: usize = 4;
const BIKE_NOTE_TITLE: &str = "Bicycle repair";
const STOPWORD_ONLY_NOTE_TITLE: &str = "Tea";

/// A semantically close note sharing no query word, a note sharing only the stopword "a" with
/// a weak cosine, and a far note sharing nothing.
fn fixing_a_bike_engine() -> SearchEngine {
    let semantic_match = test_note(BIKE_NOTE_TITLE, "Replace the worn chain, true the wheel.");
    let stopword_only_match = test_note(STOPWORD_ONLY_NOTE_TITLE, "a cup of tea and a biscuit");
    let unrelated = test_note("Garden", "roses compost soil");
    let vectors = vec![
        fresh_vectors(
            &semantic_match,
            vector_at_cosine(TEST_VECTOR_DIMENSIONS, 0.9),
        ),
        fresh_vectors(
            &stopword_only_match,
            vector_at_cosine(TEST_VECTOR_DIMENSIONS, 0.1),
        ),
        fresh_vectors(&unrelated, vector_at_cosine(TEST_VECTOR_DIMENSIONS, 0.05)),
    ];
    SearchEngine::build_from_vectors(
        vec![semantic_match, stopword_only_match, unrelated],
        vectors,
        &Config::default(),
    )
}

fn query_axis() -> crate::embeddings::Embedding {
    unit_vector(TEST_VECTOR_DIMENSIONS, 0)
}

fn sqlite_search(
    engine: &SearchEngine,
    query: &str,
    query_embedding: Option<&crate::embeddings::Embedding>,
) -> SearchResults {
    let dir = tempfile::tempdir().unwrap();
    let mut index = SqliteSearchIndex::open(dir.path()).unwrap();
    index.rebuild_from_engine(engine).unwrap();
    index
        .search(engine, query, &SearchFilter::default(), query_embedding)
        .unwrap()
}

fn assert_semantic_note_beats_stopword_match(results: &SearchResults, lane: &str) {
    assert_eq!(
        results.hits[0].title,
        BIKE_NOTE_TITLE,
        "{lane}: vector-only note with cosine 0.9 must rank first, got {:?}",
        results
            .hits
            .iter()
            .map(|hit| &hit.title)
            .collect::<Vec<_>>()
    );
    let stopword_hit = results
        .hits
        .iter()
        .find(|hit| hit.title == STOPWORD_ONLY_NOTE_TITLE)
        .expect("the weak vector match still appears");
    assert_eq!(
        stopword_hit.ranking_signals.bm25, 0.0,
        "{lane}: matching only the stopword \"a\" earns no keyword credit"
    );
}

#[test]
fn stopword_only_match_does_not_outrank_vector_match_in_memory() {
    let engine = fixing_a_bike_engine();
    let results = engine.search_with_query_embedding("fixing a bike", &[], Some(&query_axis()));
    assert_semantic_note_beats_stopword_match(&results, "in-memory");
}

#[test]
fn stopword_only_match_does_not_outrank_vector_match_in_sqlite() {
    let engine = fixing_a_bike_engine();
    let results = sqlite_search(&engine, "fixing a bike", Some(&query_axis()));
    assert_semantic_note_beats_stopword_match(&results, "sqlite");
}

#[test]
fn all_stopword_query_still_returns_keyword_hits_in_both_paths() {
    let engine = fixing_a_bike_engine();
    // No query embedding: any hit must come from the keyword (or exact) lanes.
    let in_memory = engine.search_with_query_embedding("a the", &[], None);
    let persisted = sqlite_search(&engine, "a the", None);
    for (lane, results) in [("in-memory", in_memory), ("sqlite", persisted)] {
        assert!(
            results
                .hits
                .iter()
                .any(|hit| hit.title == STOPWORD_ONLY_NOTE_TITLE && hit.ranking_signals.bm25 > 0.0),
            "{lane}: an all-stopword query keeps its terms and matches on them"
        );
    }
}

#[test]
fn vector_signal_reports_the_weighted_contribution() {
    let engine = fixing_a_bike_engine();
    let config = Config::default();
    let results = engine.search_with_query_embedding("fixing a bike", &[], Some(&query_axis()));
    let top_signals = &results.hits[0].ranking_signals;
    let expected_vector = crate::search::rrf::rrf_contribution(
        0,
        config.search.rrf_k,
        config.search.rrf_vector_weight,
    );
    assert!((top_signals.vector - expected_vector).abs() < f32::EPSILON);
    let lane_sum = top_signals.exact + top_signals.bm25 + top_signals.vector;
    assert!((top_signals.total - lane_sum).abs() < f32::EPSILON);
}
