//! Unit tests for [`relevance_from_ranking_signals`], the display relevance behind the search
//! row's "74%" and the REST/MCP `relevance`.

use super::*;

/// One retriever ranking a note first, at the default RRF k = 60.
const TOP_RANK_CONTRIBUTION: f32 = 1.0 / 61.0;

fn signals(exact: f32, bm25: f32, vector: f32, vector_similarity: f32) -> SearchRankingSignals {
    SearchRankingSignals {
        exact,
        bm25,
        vector,
        total: exact + bm25 + vector,
        vector_similarity,
    }
}

#[test]
fn no_signal_is_zero_relevance() {
    assert_eq!(
        relevance_from_ranking_signals(&signals(0.0, 0.0, 0.0, 0.0)),
        0.0
    );
}

#[test]
fn a_meaning_only_hit_shows_its_cosine_similarity() {
    let relevance = relevance_from_ranking_signals(&signals(0.0, 0.0, 0.01, 0.63));
    assert!((relevance - 0.63).abs() < 1e-6);
}

#[test]
fn word_matches_alone_are_capped_below_certainty() {
    let strong_words_only = signals(TOP_RANK_CONTRIBUTION * 4.0, 0.0, 0.0, 0.0);
    assert!((relevance_from_ranking_signals(&strong_words_only) - 0.72).abs() < 1e-6);
}

#[test]
fn agreeing_retrievers_lift_relevance() {
    let one = relevance_from_ranking_signals(&signals(0.0, 0.0, 0.01, 0.5));
    let two = relevance_from_ranking_signals(&signals(0.0, 0.001, 0.01, 0.5));
    let three = relevance_from_ranking_signals(&signals(0.001, 0.001, 0.01, 0.5));
    assert!((two - (0.5 + 0.5 * 0.04)).abs() < 1e-6);
    assert!((three - (0.5 + 0.5 * 0.08)).abs() < 1e-6);
    assert!(one < two && two < three);
}

#[test]
fn non_finite_and_out_of_range_signals_stay_in_unit_interval() {
    let nan = relevance_from_ranking_signals(&signals(0.0, 0.0, 0.0, f32::NAN));
    assert_eq!(nan, 0.0);
    let above = relevance_from_ranking_signals(&signals(1.0, 1.0, 1.0, 2.0));
    assert_eq!(above, 1.0);
}
