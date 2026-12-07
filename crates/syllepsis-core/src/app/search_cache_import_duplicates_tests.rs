//! The import duplicate check through the cache: matches with titles, privacy gating (before and
//! during a job), the per-request item limit, and the lexical-only report.

use super::*;
use crate::app::lifecycle::{set_note_exclude_from_search, set_note_hidden};
use crate::app::search_cache::test_support::save_embedded_note;
use crate::embeddings::{EmbeddingProvider, HashingEmbedder};
use crate::model::{Note, ObjectType};
use crate::search::import_duplicates::ImportSemanticCoverage;
use crate::search::overlap_test_support::body_of_paragraphs;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Import check").unwrap();
    (dir, book)
}

fn add_embedded(book: &Book, cache: &SearchCorpusCache, title: &str, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    save_embedded_note(book, cache, &note);
    note
}

fn item(item_key: &str, body: &str) -> ImportDuplicateCheckItem {
    ImportDuplicateCheckItem {
        item_key: item_key.into(),
        title: "Pasted".into(),
        body: body.into(),
    }
}

fn lexical_report(
    book: &Book,
    cache: &SearchCorpusCache,
    items: Vec<ImportDuplicateCheckItem>,
) -> ImportDuplicateCheckReport {
    let job = cache.prepare_import_duplicate_check(book, items).unwrap();
    job.run(ImportDuplicateQueryEmbeddings {
        embeddings: Vec::new(),
        semantic_unavailable_reason: Some("no embedding model".into()),
    })
}

fn matched_titles(report: &ImportDuplicateCheckReport, item_key: &str) -> Vec<String> {
    report
        .items
        .iter()
        .find(|entry| entry.item_key == item_key)
        .expect("every item gets a result")
        .matches
        .iter()
        .map(|candidate| candidate.title.clone())
        .collect()
}

#[test]
fn a_repeated_paragraph_is_reported_with_the_note_title_and_new_text_is_not() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..20));

    let report = lexical_report(
        &book,
        &cache,
        vec![
            item("a", &body_of_paragraphs([5, 6])),
            item("b", &body_of_paragraphs(300..302)),
        ],
    );

    assert_eq!(matched_titles(&report, "a"), vec!["Long".to_string()]);
    assert_eq!(report.items[0].matches[0].note_id, long.id.to_string());
    assert!(matched_titles(&report, "b").is_empty());
    // Lexical only, and the report says why.
    assert!(report
        .items
        .iter()
        .all(|entry| entry.semantic_coverage == ImportSemanticCoverage::Unavailable));
    assert_eq!(
        report.semantic_unavailable_reason.as_deref(),
        Some("no embedding model")
    );
}

#[test]
fn hidden_and_search_excluded_notes_are_never_matches() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let hidden = add_embedded(&book, &cache, "Secret diary", &body_of_paragraphs(0..5));
    let excluded = add_embedded(&book, &cache, "Excluded", &body_of_paragraphs(10..15));
    set_note_hidden(&book, hidden.id.as_str(), true).unwrap();
    set_note_exclude_from_search(&book, excluded.id.as_str(), true).unwrap();

    let report = lexical_report(
        &book,
        &cache,
        vec![
            item("a", &body_of_paragraphs([1, 2])),
            item("b", &body_of_paragraphs([11, 12])),
        ],
    );

    assert!(report.items.iter().all(|entry| entry.matches.is_empty()));
}

#[test]
fn a_note_gated_while_the_job_ran_is_dropped_before_anything_is_shown() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..10));
    let mut report = lexical_report(&book, &cache, vec![item("a", &body_of_paragraphs([3, 4]))]);
    assert_eq!(report.items[0].matches.len(), 1);

    set_note_hidden(&book, long.id.as_str(), true).unwrap();
    cache
        .current_corpus_membership(&book)
        .unwrap()
        .retain_in_import_duplicates(&mut report);

    assert!(report.items[0].matches.is_empty());
}

#[test]
fn query_embeddings_add_the_semantic_signal() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..10));
    let job = cache
        .prepare_import_duplicate_check(&book, vec![item("a", &body_of_paragraphs([4]))])
        .unwrap();
    let plan = job.semantic_query_plan();
    let embedder = HashingEmbedder::new(book.config.embedding.dimensions);
    let embeddings = plan
        .query_texts
        .iter()
        .map(|text| text.as_deref().map(|text| embedder.embed(text)))
        .collect();

    let report = job.run(ImportDuplicateQueryEmbeddings {
        embeddings,
        semantic_unavailable_reason: None,
    });

    assert_eq!(
        report.items[0].semantic_coverage,
        ImportSemanticCoverage::Checked
    );
    let found = &report.items[0].matches[0];
    assert_eq!(found.title, "Long");
    assert!(found.semantic_similarity.is_some(), "{found:?}");
}

#[test]
fn too_many_items_in_one_request_are_refused() {
    let (_dir, mut book) = book();
    book.config.import_duplicates.item_limit_per_request = 1;
    let cache = SearchCorpusCache::default();
    let refused =
        cache.prepare_import_duplicate_check(&book, vec![item("a", "one"), item("b", "two")]);
    assert!(refused.is_err());
}

#[test]
fn coverage_names_short_items_and_counts_notes_not_yet_embedded() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    add_embedded(&book, &cache, "Embedded", &body_of_paragraphs(0..3));
    // Saved without a sidecar: the worker has not embedded it yet.
    let mut pending = book.new_note(ObjectType::Note, "Pending").unwrap();
    pending.body = body_of_paragraphs(50..52);
    book.save_note(&pending).unwrap();
    cache.invalidate(crate::app::search_cache::CacheScope::note(&pending.id));

    let job = cache
        .prepare_import_duplicate_check(
            &book,
            vec![item("long", &body_of_paragraphs([1])), item("short", "")],
        )
        .unwrap();
    let embedder = HashingEmbedder::new(book.config.embedding.dimensions);
    let embeddings = job
        .semantic_query_plan()
        .query_texts
        .iter()
        .map(|text| text.as_deref().map(|text| embedder.embed(text)))
        .collect();
    let report = job.run(ImportDuplicateQueryEmbeddings {
        embeddings,
        semantic_unavailable_reason: None,
    });

    assert_eq!(
        report.items[0].semantic_coverage,
        ImportSemanticCoverage::Checked
    );
    assert_eq!(
        report.items[1].semantic_coverage,
        ImportSemanticCoverage::TooShort
    );
    assert_eq!(report.notes_compared_by_wording_only, 1);
}
