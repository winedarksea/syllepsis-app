//! Overlap queries and containment diagnostics through the cache: the 3-in-30 fixture, book
//! positions, privacy gating, and per-note updates of the cached shingles and scan.

use super::*;
use crate::app::lifecycle::{set_note_exclude_from_search, set_note_hidden};
use crate::app::search_cache::CacheScope;
use crate::embeddings::repository::write_test_sidecars;
use crate::model::{Category, ObjectType, PriorEdge};
use crate::search::overlap_test_support::body_of_paragraphs;
use crate::search::{DuplicateKind, OverlapDirection, PairDirection};

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Overlap").unwrap();
    (dir, book)
}

/// Save a note and write its sidecar (as the embedding worker would), telling the cache.
fn add_embedded(book: &Book, cache: &SearchCorpusCache, title: &str, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    book.save_note(&note).unwrap();
    write_test_sidecars(book, std::slice::from_ref(&note));
    cache.invalidate(CacheScope::note(&note.id));
    note
}

fn rewrite_embedded(book: &Book, cache: &SearchCorpusCache, note: &mut Note, body: &str) {
    note.body = body.to_string();
    book.save_note(note).unwrap();
    write_test_sidecars(book, std::slice::from_ref(note));
    cache.invalidate(CacheScope::note(&note.id));
}

fn containment_pairs(book: &Book, cache: &SearchCorpusCache) -> Vec<crate::search::DuplicatePair> {
    cache
        .embedding_diagnostics(book)
        .unwrap()
        .duplicates
        .into_iter()
        .filter(|pair| pair.kind == DuplicateKind::Containment)
        .collect()
}

#[test]
fn three_paragraphs_inside_a_thirty_paragraph_note_are_flagged_with_book_positions() {
    let (_dir, book) = book();
    let mut kitchen = Category::new("kitchen");
    kitchen.long_name = "Kitchen".into();
    book.store.write_category(&kitchen).unwrap();
    let cache = SearchCorpusCache::default();
    let mut long = book.new_note(ObjectType::Note, "Long").unwrap();
    long.body = body_of_paragraphs(0..30);
    long.prior = Some(PriorEdge::starts_category("kitchen"));
    book.save_note(&long).unwrap();
    write_test_sidecars(&book, std::slice::from_ref(&long));
    let short = add_embedded(&book, &cache, "Short", &body_of_paragraphs([20, 21, 22]));
    add_embedded(&book, &cache, "Unrelated", &body_of_paragraphs(200..203));

    let candidates = cache.overlap_candidates(&book, short.id.as_str()).unwrap();
    assert_eq!(candidates.len(), 1, "{candidates:?}");
    let candidate = &candidates[0];
    assert_eq!(candidate.note_id, long.id.to_string());
    assert_eq!(candidate.direction, OverlapDirection::QueryInCandidate);
    assert_eq!(candidate.matches.len(), 3);
    let position = candidate.candidate_position.as_ref().unwrap();
    assert_eq!(position.chapter_path, vec!["Kitchen"]);
    assert_eq!(position.ordinal, 0);
    assert!(
        candidate.query_position.is_none(),
        "the short note is unsorted"
    );

    let pairs = containment_pairs(&book, &cache);
    assert_eq!(pairs.len(), 1, "{pairs:?}");
    let pair = &pairs[0];
    let short_is_a = short.id.ulid() < long.id.ulid();
    let expected = if short_is_a {
        PairDirection::AInB
    } else {
        PairDirection::BInA
    };
    assert_eq!(pair.direction, expected);
    assert!(pair.score > 0.95);
}

#[test]
fn identical_notes_stay_a_single_near_duplicate_pair() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    add_embedded(&book, &cache, "One", &body_of_paragraphs(0..3));
    add_embedded(&book, &cache, "Two", &body_of_paragraphs(0..3));
    let duplicates = cache.embedding_diagnostics(&book).unwrap().duplicates;
    assert_eq!(duplicates.len(), 1, "{duplicates:?}");
    assert_eq!(duplicates[0].kind, DuplicateKind::NearDuplicate);
    assert_eq!(duplicates[0].direction, PairDirection::Mutual);
    assert_eq!(duplicates[0].score, duplicates[0].similarity);
}

#[test]
fn gated_notes_are_never_candidates_nor_queried() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..30));
    let hidden = add_embedded(&book, &cache, "Hidden copy", &body_of_paragraphs([1, 2, 3]));
    let excluded = add_embedded(
        &book,
        &cache,
        "Excluded copy",
        &body_of_paragraphs([4, 5, 6]),
    );
    assert_eq!(
        cache
            .overlap_candidates(&book, long.id.as_str())
            .unwrap()
            .len(),
        2
    );
    assert_eq!(containment_pairs(&book, &cache).len(), 2);

    set_note_hidden(&book, hidden.id.as_str(), true).unwrap();
    set_note_exclude_from_search(&book, excluded.id.as_str(), true).unwrap();

    assert!(cache
        .overlap_candidates(&book, long.id.as_str())
        .unwrap()
        .is_empty());
    assert!(cache
        .overlap_candidates(&book, hidden.id.as_str())
        .unwrap()
        .is_empty());
    assert!(cache
        .overlap_candidates(&book, excluded.id.as_str())
        .unwrap()
        .is_empty());
    assert!(containment_pairs(&book, &cache).is_empty());
}

#[test]
fn edits_update_the_cached_scan_per_note() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..30));
    let mut short = add_embedded(&book, &cache, "Short", &body_of_paragraphs([7, 8, 9]));
    assert_eq!(containment_pairs(&book, &cache).len(), 1);

    rewrite_embedded(&book, &cache, &mut short, &body_of_paragraphs(300..303));
    assert!(containment_pairs(&book, &cache).is_empty());
    assert!(cache
        .overlap_candidates(&book, long.id.as_str())
        .unwrap()
        .is_empty());

    let copy = add_embedded(&book, &cache, "Copy", &body_of_paragraphs([12, 13, 14]));
    let pairs = containment_pairs(&book, &cache);
    assert_eq!(pairs.len(), 1);
    let ids = [pairs[0].a_id.clone(), pairs[0].b_id.clone()];
    assert!(ids.contains(&copy.id.to_string()) && ids.contains(&long.id.to_string()));

    // The scan and shingles were carried over rather than rebuilt.
    let state = cache.lock_state();
    let overlap = &state.cached.as_ref().unwrap().overlap;
    assert!(overlap.has_cached_scan_and_shingles());
}

/// Unembedded notes, so pairs come from lexical containment alone and the cap decides them.
fn add_unembedded(book: &Book, title: &str, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    book.save_note(&note).unwrap();
    note
}

fn pair_keys(book: &Book, cache: &SearchCorpusCache) -> Vec<(String, String, String)> {
    let mut keys: Vec<_> = containment_pairs(book, cache)
        .into_iter()
        .map(|pair| {
            (
                pair.a_id,
                pair.b_id,
                format!("{:?}{:.4}", pair.direction, pair.score),
            )
        })
        .collect();
    keys.sort();
    keys
}

#[test]
fn incremental_scan_matches_a_full_rebuild_when_shingles_cross_the_frequency_cap() {
    let (_dir, mut book) = book();
    book.config.overlap.shingle_max_document_frequency = 2;
    let cache = SearchCorpusCache::default();
    let shared = body_of_paragraphs(0..4);
    add_unembedded(&book, "First", &shared);
    add_unembedded(&book, "Second", &shared);
    add_unembedded(&book, "Bystander", &body_of_paragraphs(40..44));
    assert_eq!(
        pair_keys(&book, &cache).len(),
        1,
        "two holders: under the cap"
    );

    // A third holder pushes every shared shingle over the cap: the first pair must go, though
    // neither of its notes changed.
    let mut third = add_unembedded(&book, "Third", &shared);
    let after_crossing = pair_keys(&book, &cache);
    assert_eq!(
        after_crossing,
        pair_keys(&book, &SearchCorpusCache::default())
    );
    assert!(after_crossing.is_empty());

    // Rewriting the third note drops the shingles back under the cap: the pair returns.
    third.body = body_of_paragraphs(80..84);
    book.save_note(&third).unwrap();
    let after_falling_back = pair_keys(&book, &cache);
    assert_eq!(
        after_falling_back,
        pair_keys(&book, &SearchCorpusCache::default())
    );
    assert_eq!(after_falling_back.len(), 1);
}

#[test]
fn a_diagnostics_scan_finished_after_a_save_is_returned_but_not_kept() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..30));
    add_embedded(&book, &cache, "Short", &body_of_paragraphs([3, 4, 5]));
    let job = cache.prepare_embedding_diagnostics(&book).unwrap();
    // The cache stays usable while the job is out (no lock is held), and a save moves it on.
    add_embedded(&book, &cache, "Later", &body_of_paragraphs(500..503));
    cache.engine(&book).unwrap();
    let diagnostics = cache.finish_embedding_diagnostics(job);
    assert_eq!(
        diagnostics
            .duplicates
            .iter()
            .filter(|pair| pair.kind == DuplicateKind::Containment)
            .count(),
        1
    );
    let state = cache.lock_state();
    assert!(!state
        .cached
        .as_ref()
        .unwrap()
        .overlap
        .has_cached_scan_and_shingles());
}

#[test]
fn membership_drops_notes_that_left_the_corpus_after_a_job_ran() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let long = add_embedded(&book, &cache, "Long", &body_of_paragraphs(0..30));
    let short = add_embedded(&book, &cache, "Short", &body_of_paragraphs([3, 4, 5]));
    let job = cache
        .prepare_overlap_candidates(&book, short.id.as_str())
        .unwrap();
    let candidates = job.run();
    assert_eq!(candidates.len(), 1);
    set_note_hidden(&book, long.id.as_str(), true).unwrap();
    let membership = cache.current_corpus_membership(&book).unwrap();
    assert!(membership
        .retain_in_candidates(short.id.as_str(), candidates.clone())
        .is_empty());
    set_note_hidden(&book, long.id.as_str(), false).unwrap();
    set_note_hidden(&book, short.id.as_str(), true).unwrap();
    let membership = cache.current_corpus_membership(&book).unwrap();
    assert!(membership
        .retain_in_candidates(short.id.as_str(), candidates)
        .is_empty());
}
