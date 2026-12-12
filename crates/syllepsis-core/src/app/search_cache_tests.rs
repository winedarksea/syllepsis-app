//! Behaviour of the cached `Active` search engine: reuse, per-note refresh, privacy gating, and
//! that the related carousel never builds the lexical index.

use super::*;
use crate::app::lifecycle::{set_category_hide_tagged_notes, set_note_exclude_from_search};
use crate::embeddings::repository::write_test_sidecars;
use crate::embeddings::NoteEmbeddingStatus;
use crate::model::ObjectType;
use crate::search::SearchFilter;
use crate::storage::layout;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Cache").unwrap();
    (dir, book)
}

fn add(book: &Book, title: &str, body: &str, categories: &[&str]) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    book.save_note(&note).unwrap();
    note
}

fn status_of(snapshot: &CachedSearchEngine, note: &Note) -> NoteEmbeddingStatus {
    let engine = snapshot.engine();
    let index = engine
        .notes()
        .iter()
        .position(|cached| cached.id == note.id)
        .expect("note is in the cached corpus");
    engine.vectors()[index].status
}

#[test]
fn unchanged_book_reuses_the_same_engine() {
    let (_dir, book) = book();
    add(&book, "Compost", "compost soil garden", &["garden"]);
    let cache = SearchCorpusCache::default();
    let first = cache.engine(&book).unwrap();
    let second = cache.engine(&book).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
}

#[test]
fn sidecar_written_outside_the_store_shows_after_note_invalidation() {
    let (_dir, book) = book();
    let note = add(&book, "Compost", "compost soil garden", &["garden"]);
    let cache = SearchCorpusCache::default();
    assert!(matches!(
        status_of(&cache.engine(&book).unwrap(), &note),
        NoteEmbeddingStatus::Awaiting(_)
    ));

    // The embedding worker writes sidecars through its own book, so only an explicit
    // invalidation (the note-embedded listener) tells the cache.
    write_test_sidecars(&book, std::slice::from_ref(&note));
    assert!(matches!(
        status_of(&cache.engine(&book).unwrap(), &note),
        NoteEmbeddingStatus::Awaiting(_)
    ));
    cache.invalidate(CacheScope::note(&note.id));
    assert!(matches!(
        status_of(&cache.engine(&book).unwrap(), &note),
        NoteEmbeddingStatus::Embedded { .. }
    ));
}

#[test]
fn saves_through_the_store_refresh_without_invalidation() {
    let (_dir, book) = book();
    let mut note = add(&book, "Compost", "compost soil garden", &["garden"]);
    let cache = SearchCorpusCache::default();
    let before = cache.engine(&book).unwrap();

    note.title = "Renamed compost".into();
    book.save_note(&note).unwrap();
    let created = add(&book, "Wiring", "breaker panel", &["electrical"]);
    let after = cache.engine(&book).unwrap();

    assert!(!Arc::ptr_eq(&before, &after));
    assert_ne!(before.generation(), after.generation());
    let titles: Vec<&str> = after
        .engine()
        .notes()
        .iter()
        .map(|cached| cached.title.as_str())
        .collect();
    assert_eq!(titles.len(), 2);
    assert!(titles.contains(&note.title.as_str()));
    assert!(titles.contains(&created.title.as_str()));
}

#[test]
fn a_note_excluded_from_search_drops_out_on_the_next_call() {
    let (_dir, book) = book();
    let kept = add(&book, "Kept", "compost soil", &[]);
    let gated = add(&book, "Gated", "compost secret", &[]);
    let cache = SearchCorpusCache::default();
    assert_eq!(cached_note_ulids(&cache.engine(&book).unwrap()).len(), 2);

    set_note_exclude_from_search(&book, gated.id.as_str(), true).unwrap();
    let ulids = cached_note_ulids(&cache.engine(&book).unwrap());
    assert!(ulids.contains(kept.id.ulid()));
    assert!(!ulids.contains(gated.id.ulid()));
}

#[test]
fn a_category_hiding_notes_gates_them_even_when_set_through_another_store() {
    let (_dir, book) = book();
    let kept = add(&book, "Kept", "compost soil", &["garden"]);
    let gated = add(&book, "Diary", "private words", &["journal"]);
    let cache = SearchCorpusCache::default();
    assert_eq!(cached_note_ulids(&cache.engine(&book).unwrap()).len(), 2);

    // A second handle on the same folder (like another program) leaves this store's change log
    // untouched; the per-call category flag check must still catch it.
    let other_handle = Book::open(&book.root).unwrap();
    set_category_hide_tagged_notes(&other_handle, "journal", true).unwrap();
    let ulids = cached_note_ulids(&cache.engine(&book).unwrap());
    assert!(ulids.contains(kept.id.ulid()));
    assert!(!ulids.contains(gated.id.ulid()));
}

#[test]
fn external_note_edit_is_seen_after_invalidation() {
    let (_dir, book) = book();
    let note = add(&book, "Original", "compost soil", &[]);
    let cache = SearchCorpusCache::default();
    cache.engine(&book).unwrap();

    let path = book.root.join(layout::note_filename(&note.id));
    let edited = std::fs::read_to_string(&path)
        .unwrap()
        .replace("title: Original", "title: Edited elsewhere");
    std::fs::write(&path, edited).unwrap();
    cache.invalidate_notes([note.id.ulid().to_string()]);

    let snapshot = cache.engine(&book).unwrap();
    assert_eq!(snapshot.engine().notes()[0].title, "Edited elsewhere");
}

#[test]
fn a_non_ulid_invalidation_rebuilds_everything() {
    let (_dir, book) = book();
    add(&book, "Compost", "compost soil", &[]);
    let cache = SearchCorpusCache::default();
    let before = cache.engine(&book).unwrap();
    cache.invalidate_notes(["not-a-ulid".to_string()]);
    assert!(!Arc::ptr_eq(&before, &cache.engine(&book).unwrap()));
}

#[test]
fn related_and_diagnostics_never_build_the_lexical_index() {
    let (_dir, book) = book();
    let first = add(
        &book,
        "Compost A",
        "compost soil greens garden",
        &["garden"],
    );
    let second = add(&book, "Compost B", "garden compost pile soil", &["garden"]);
    write_test_sidecars(&book, &[first.clone(), second]);
    let cache = SearchCorpusCache::default();

    let related = crate::app::search::related_notes(&book, &cache, first.id.as_str()).unwrap();
    assert!(!related.is_empty());
    crate::app::search::embedding_diagnostics(&book, &cache).unwrap();
    assert_eq!(
        cache.engine(&book).unwrap().engine().lexical_index_state(),
        (false, false)
    );

    // App search ranks through SQLite FTS: it needs document text but still not BM25.
    crate::app::search::search(&book, &cache, "compost", &SearchFilter::default()).unwrap();
    assert_eq!(
        cache.engine(&book).unwrap().engine().lexical_index_state(),
        (true, false)
    );
}

#[test]
fn search_index_records_the_cache_generation_it_was_written_from() {
    let (_dir, book) = book();
    add(&book, "Compost", "compost soil", &[]);
    let cache = SearchCorpusCache::default();
    crate::app::search::search(&book, &cache, "compost", &SearchFilter::default()).unwrap();
    let generation = cache.engine(&book).unwrap().generation().to_string();

    let connection = rusqlite::Connection::open(
        layout::derived_dir(&book.root).join(crate::search::sqlite_index::SQLITE_SEARCH_DB),
    )
    .unwrap();
    let stored: String = connection
        .query_row(
            "SELECT value FROM search_meta WHERE key = ?1",
            [crate::search::sqlite_index::SYNCED_GENERATION_KEY],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, generation);
}

#[test]
fn invalidate_all_drops_the_cached_corpus_at_once() {
    let (_dir, book) = book();
    add(&book, "Diary", "private plaintext", &[]);
    let cache = SearchCorpusCache::default();
    cache.engine(&book).unwrap();
    cache.invalidate_all();
    assert!(cache.lock_state().cached.is_none());
}

#[test]
fn unwatched_external_changes_rebuild_on_every_call() {
    let (_dir, book) = book();
    add(&book, "Compost", "compost soil garden", &[]);
    let cache = SearchCorpusCache::default();
    cache.set_external_changes_unwatched(true);
    let first = cache.engine(&book).unwrap();
    let second = cache.engine(&book).unwrap();
    assert_ne!(first.generation(), second.generation());

    cache.set_external_changes_unwatched(false);
    let third = cache.engine(&book).unwrap();
    let fourth = cache.engine(&book).unwrap();
    assert_eq!(third.generation(), fourth.generation());
}

#[test]
fn cached_corpus_carries_passage_vectors_until_the_body_changes() {
    let (_dir, book) = book();
    let paragraph = |word: &str| vec![word; 30].join(" ");
    let mut note = add(
        &book,
        "Chapter",
        &format!("{}\n\n{}", paragraph("kitchen"), paragraph("garden")),
        &[],
    );
    write_test_sidecars(&book, std::slice::from_ref(&note));
    let cache = SearchCorpusCache::default();
    let snapshot = cache.engine(&book).unwrap();
    let corpus = snapshot.engine().semantic_corpus();
    let index = corpus.index_of(note.id.as_str()).unwrap();
    assert_eq!(
        corpus.passages_of(index).map(|passages| passages.len()),
        Some(2)
    );

    note.body.push_str(" more");
    book.save_note(&note).unwrap();
    let refreshed = cache.engine(&book).unwrap();
    let corpus = refreshed.engine().semantic_corpus();
    let index = corpus.index_of(note.id.as_str()).unwrap();
    assert!(corpus.passages_of(index).is_none());
}

/// A cache that has served one search over a one-note book.
fn searched_compost_book() -> (tempfile::TempDir, Book, SearchCorpusCache) {
    let (dir, book) = book();
    add(&book, "Compost", "compost soil", &[]);
    let cache = SearchCorpusCache::default();
    crate::app::search::search(&book, &cache, "compost", &SearchFilter::default()).unwrap();
    (dir, book, cache)
}

#[test]
fn search_keeps_one_index_connection_until_invalidate_all() {
    let (_dir, _book, cache) = searched_compost_book();
    assert!(cache.search_index.lock().unwrap().is_some());

    cache.invalidate_all();
    assert!(cache.search_index.lock().unwrap().is_none());
}

#[test]
fn a_deleted_index_file_is_reopened_rather_than_written_through_the_old_connection() {
    let (_dir, book, cache) = searched_compost_book();
    std::fs::remove_dir_all(layout::derived_dir(&book.root)).unwrap();

    let results =
        crate::app::search::search(&book, &cache, "compost", &SearchFilter::default()).unwrap();
    assert_eq!(results.hits.len(), 1);
    assert!(layout::derived_dir(&book.root)
        .join(crate::search::sqlite_index::SQLITE_SEARCH_DB)
        .exists());
}

#[test]
fn a_refresh_carries_unchanged_notes_and_their_lexical_documents_by_pointer() {
    let (_dir, book) = book();
    let unchanged = add(&book, "Compost", "compost soil", &[]);
    let mut edited = add(&book, "Wiring", "breaker panel", &[]);
    let cache = SearchCorpusCache::default();
    crate::app::search::search(&book, &cache, "compost", &SearchFilter::default()).unwrap();
    let before = cache.engine(&book).unwrap();

    edited.body.push_str(" outlets");
    book.save_note(&edited).unwrap();
    let after = cache.engine(&book).unwrap();

    let position = |snapshot: &CachedSearchEngine, note: &Note| {
        snapshot
            .engine()
            .semantic_corpus()
            .index_of(note.id.as_str())
            .unwrap()
    };
    let (old, new) = (position(&before, &unchanged), position(&after, &unchanged));
    assert!(Arc::ptr_eq(
        &before.engine().notes()[old],
        &after.engine().notes()[new]
    ));
    assert!(Arc::ptr_eq(
        &before.engine().lexical_documents()[old],
        &after.engine().lexical_documents()[new]
    ));
    let (old, new) = (position(&before, &edited), position(&after, &edited));
    assert!(!Arc::ptr_eq(
        &before.engine().lexical_documents()[old],
        &after.engine().lexical_documents()[new]
    ));
}
