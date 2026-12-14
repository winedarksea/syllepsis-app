//! Unit tests for [`SearchEngine`] retrieval, facets, filters and related notes.

use super::*;
use crate::embeddings::hashing::HashingEmbedder;
use crate::model::ObjectType;
use crate::search::filter::SearchFilter;

fn note(title: &str, body: &str, cats: &[&str]) -> Note {
    let mut n = Note::new(ObjectType::Note, title, "syllepsis_001");
    n.body = body.to_string();
    n.categories = cats.iter().map(|c| c.to_string()).collect();
    n
}

fn engine(notes: Vec<Note>) -> SearchEngine {
    let config = Config::default();
    let provider = Box::new(HashingEmbedder::new(config.embedding.dimensions));
    SearchEngine::build(notes, provider, &config)
}

fn corpus() -> Vec<Note> {
    vec![
        note(
            "Kitchen wiring",
            "Install the breaker panel and outlets in the kitchen.",
            &["electrical"],
        ),
        note(
            "Garden beds",
            "Roses need rich soil and regular compost and watering.",
            &["garden"],
        ),
        note(
            "Breaker safety",
            "Always switch the breaker panel off before any electrical work.",
            &["electrical", "safety"],
        ),
        note(
            "Compost guide",
            "A good compost pile balances greens and browns for the garden.",
            &["garden"],
        ),
    ]
}

#[test]
fn finds_relevant_notes_and_ranks_them() {
    let e = engine(corpus());
    let results = e.search("breaker panel", &[]);
    assert!(!results.hits.is_empty());
    // The two electrical notes mention the breaker panel; one of them ranks first.
    assert!(
        results.hits[0].title.to_lowercase().contains("kitchen")
            || results.hits[0].title.to_lowercase().contains("breaker")
    );
}

#[test]
fn category_facets_count_unfiltered_matches() {
    let e = engine(corpus());
    let results = e.search("the", &[]); // a common word appears across notes
    let electrical = results
        .facets
        .iter()
        .find(|f| f.category == "electrical")
        .map(|f| f.count)
        .unwrap_or(0);
    assert!(electrical >= 1);
}

#[test]
fn category_filter_narrows_hits_only() {
    let e = engine(corpus());
    let all = e.search("breaker compost", &[]);
    let filtered = e.search("breaker compost", &["garden".into()]);
    assert!(filtered.hits.len() <= all.hits.len());
    assert!(filtered
        .hits
        .iter()
        .all(|h| h.categories.contains(&"garden".to_string())));
    // Facets still expose the electrical option even though it is filtered out.
    assert!(filtered.facets.iter().any(|f| f.category == "electrical"));
}

#[test]
fn related_prefers_same_category_neighbors() {
    let e = engine(corpus());
    let target = e.notes()[1].id.to_string(); // "Garden beds"
    let related = e.related(&target);
    assert!(!related.is_empty());
    // The compost note (same #garden) should be the top related neighbor.
    assert!(related[0].title.to_lowercase().contains("compost"));
    assert!(related[0].shares_category);
}

#[test]
fn diagnostics_flags_near_duplicates() {
    let mut notes = corpus();
    // Add an almost-identical note to the kitchen one.
    notes.push(note(
        "Kitchen wiring copy",
        "Install the breaker panel and outlets in the kitchen.",
        &["electrical"],
    ));
    let e = engine(notes);
    let diag = e.diagnostics();
    assert!(
        diag.duplicates
            .iter()
            .any(|d| d.a_title.contains("Kitchen") && d.b_title.contains("Kitchen")),
        "the duplicated kitchen note should be detected"
    );
}

#[test]
fn empty_query_returns_no_hits() {
    let e = engine(corpus());
    assert!(e.search("   ", &[]).hits.is_empty());
}

#[test]
fn hit_populates_new_fields() {
    let e = engine(corpus());
    let results = e.search("breaker panel", &[]);
    assert!(!results.hits.is_empty());
    let hit = &results.hits[0];
    // object_type should default to Note
    assert_eq!(hit.object_type, ObjectType::Note);
    // body_len reflects char count of the body
    assert!(hit.body_len > 0);
    // first_line is the body's opening line, so untitled notes have a label
    assert!(!hit.first_line.is_empty());
}

#[test]
fn search_hit_first_line_is_the_plain_text_opening_line() {
    let mut untitled = note("", "\n## Porch **repairs**\nsecond line", &["house"]);
    untitled.title = String::new();
    let e = engine(vec![untitled]);
    let results = e.search("porch", &[]);
    assert_eq!(results.hits[0].first_line, "Porch repairs");
}

#[test]
fn passes_filter_applies_starred_and_type_predicates() {
    let e = engine(corpus());
    // No notes are starred by default — starred_only should exclude all
    let filter = SearchFilter {
        starred_only: true,
        ..Default::default()
    };
    assert!(corpus()
        .iter()
        .enumerate()
        .all(|(idx, _)| !e.passes_filter(idx, &filter)));

    // Empty filter passes everything
    let empty = SearchFilter::default();
    assert!(corpus()
        .iter()
        .enumerate()
        .all(|(idx, _)| e.passes_filter(idx, &empty)));

    // Category filter: only idx 0 and 2 are electrical
    let cat_filter = SearchFilter {
        categories: vec!["electrical".into()],
        ..Default::default()
    };
    assert!(e.passes_filter(0, &cat_filter)); // Kitchen wiring — electrical
    assert!(!e.passes_filter(1, &cat_filter)); // Garden beds — garden only
}

#[test]
fn passages_per_hit_follow_the_search_config() {
    let body = "One alpha.\n\nTwo alpha.\n\nThree alpha.";
    let mut config = Config::default();
    config.search.max_passages_per_hit = 1;
    let provider = Box::new(HashingEmbedder::new(config.embedding.dimensions));
    let limited = SearchEngine::build(vec![note("Alphas", body, &[])], provider, &config);
    assert_eq!(limited.search("alpha", &[]).hits[0].passages.len(), 1);
    let default_engine = engine(vec![note("Alphas", body, &[])]);
    assert_eq!(
        default_engine.search("alpha", &[]).hits[0].passages.len(),
        Config::default().search.max_passages_per_hit
    );
}

#[test]
fn every_hit_carries_the_relevance_of_its_ranking_signals() {
    let e = engine(corpus());
    let results = e.search("breaker panel", &[]);
    assert!(!results.hits.is_empty());
    for hit in &results.hits {
        assert_eq!(
            hit.relevance,
            relevance_from_ranking_signals(&hit.ranking_signals)
        );
        assert!((0.0..=1.0).contains(&hit.relevance));
    }
}
