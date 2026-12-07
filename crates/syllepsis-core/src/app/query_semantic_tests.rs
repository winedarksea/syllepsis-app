//! The API's semantic tools: gated ids answer as not found, gated notes never appear as results,
//! withheld category names are stripped, and dismissed duplicate pairs stay out.

use super::*;
use crate::app::duplicate_review::{dismiss_duplicate_pair, duplicate_review_queue};
use crate::app::lifecycle::{set_category_hidden, set_note_exclude_from_search};
use crate::app::search_cache::CacheScope;
use crate::embeddings::repository::write_test_sidecars;
use crate::model::{Note, ObjectType};
use crate::search::overlap_test_support::body_of_paragraphs;
use crate::storage::NoteStore;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Semantic").unwrap();
    (dir, book)
}

fn add_embedded(book: &Book, title: &str, body: &str, categories: &[&str]) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    note.categories = categories.iter().map(|name| name.to_string()).collect();
    book.save_note(&note).unwrap();
    write_test_sidecars(book, std::slice::from_ref(&note));
    note
}

fn exclude(book: &Book, cache: &SearchCorpusCache, note: &Note) {
    set_note_exclude_from_search(book, note.id.as_str(), true).unwrap();
    cache.invalidate(CacheScope::note(&note.id));
}

#[test]
fn related_notes_skip_gated_neighbours_and_withheld_category_names() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let body = "compost soil greens garden pile";
    let focus = add_embedded(&book, "Focus", body, &["garden"]);
    let neighbour = add_embedded(&book, "Neighbour", body, &["garden", "drafts"]);
    let excluded = add_embedded(&book, "Excluded twin", body, &["garden"]);
    set_category_hidden(&book, "drafts", true).unwrap();
    exclude(&book, &cache, &excluded);

    let related = served_related_notes(&book, &cache, focus.id.as_str(), 10)
        .unwrap()
        .expect("a served note has a related list");
    let ids: Vec<&str> = related.iter().map(|note| note.id.as_str()).collect();
    assert_eq!(ids, vec![neighbour.id.as_str()]);
    assert_eq!(related[0].categories, vec!["garden".to_string()]);
    assert!(related[0].similarity > 0.0 && related[0].similarity <= 1.0);

    assert!(
        served_related_notes(&book, &cache, excluded.id.as_str(), 10)
            .unwrap()
            .is_none(),
        "a gated note answers as not found"
    );
    assert!(served_related_notes(&book, &cache, "not-an-id", 10)
        .unwrap()
        .is_none());
}

#[test]
fn overlaps_return_only_the_queried_passages_and_never_a_gated_candidate() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, "Long", &body_of_paragraphs(0..12), &[]);
    let copy = add_embedded(&book, "Copy", &body_of_paragraphs([2, 3, 4]), &[]);
    let excluded_copy = add_embedded(&book, "Secret copy", &body_of_paragraphs([6, 7, 8]), &[]);
    exclude(&book, &cache, &excluded_copy);

    let run = |id: &str| {
        let query = prepare_served_note_overlaps(&book, &cache, id).unwrap()?;
        let candidates = query.job.run();
        let membership = cache.current_corpus_membership(&book).unwrap();
        served_overlaps_from_candidates(&membership, &query.query_note_id, candidates, 10)
    };
    let matches = run(long.id.as_str()).expect("a served note has an overlap list");
    let ids: Vec<&str> = matches.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, vec![copy.id.as_str()]);
    let long_body = &book.store.read_note(&long.id).unwrap().body;
    assert!(!matches[0].query_passages.is_empty());
    for passage in &matches[0].query_passages {
        assert!(long_body.contains(passage.trim()), "{passage}");
    }
    assert!(run(excluded_copy.id.as_str()).is_none());
}

#[test]
fn overlaps_of_a_note_gated_while_the_job_ran_read_as_not_found() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, "Long", &body_of_paragraphs(0..12), &[]);
    add_embedded(&book, "Copy", &body_of_paragraphs([2, 3, 4]), &[]);
    let query = prepare_served_note_overlaps(&book, &cache, long.id.as_str())
        .unwrap()
        .unwrap();
    let candidates = query.job.run();
    exclude(&book, &cache, &long);
    let membership = cache.current_corpus_membership(&book).unwrap();
    assert!(
        served_overlaps_from_candidates(&membership, &query.query_note_id, candidates, 10)
            .is_none()
    );
}

#[test]
fn duplicate_pairs_leave_out_dismissed_and_gated_pairs() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, "Long", &body_of_paragraphs(0..12), &[]);
    let copy = add_embedded(&book, "Copy", &body_of_paragraphs([2, 3, 4]), &[]);
    let other_long = add_embedded(&book, "Other", &body_of_paragraphs(100..112), &[]);
    let other_copy = add_embedded(
        &book,
        "Other copy",
        &body_of_paragraphs([102, 103, 104]),
        &[],
    );
    let excluded_long = add_embedded(&book, "Secret", &body_of_paragraphs(200..212), &[]);
    let excluded_copy = add_embedded(
        &book,
        "Secret copy",
        &body_of_paragraphs([202, 203, 204]),
        &[],
    );
    exclude(&book, &cache, &excluded_long);
    exclude(&book, &cache, &excluded_copy);
    dismiss_duplicate_pair(&book, other_long.id.as_str(), other_copy.id.as_str()).unwrap();

    let diagnostics = cache.embedding_diagnostics(&book).unwrap();
    assert_eq!(
        diagnostics.duplicates.len(),
        2,
        "the scan finds the served and the dismissed pair, never the gated one"
    );
    let positions = cache.book_positions(&book).unwrap();
    let queue = duplicate_review_queue(&book, &positions, diagnostics.duplicates).unwrap();
    let pairs = api_duplicate_pairs(queue, 10);
    assert_eq!(pairs.len(), 1, "{pairs:?}");
    let mut pair_ids = [pairs[0].a_id.as_str(), pairs[0].b_id.as_str()];
    pair_ids.sort();
    let mut expected = [long.id.as_str(), copy.id.as_str()];
    expected.sort();
    assert_eq!(pair_ids, expected);
    assert_eq!(pairs[0].kind, DuplicateKind::Containment);
}
