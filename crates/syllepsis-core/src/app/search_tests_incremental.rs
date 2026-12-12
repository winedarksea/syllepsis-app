//! The incrementally synced index must answer exactly like a fresh one. A shared cache follows
//! the book through creates, edits, deletes, category gates, a PIN lock, a sidecar change and
//! visibility switches; after each step every golden case must match a fresh cache over a copy of
//! the book with no `_derived` directory. Gated notes must also leave no row or text behind.

use std::path::Path;

use super::golden_tests::{golden_cases, run_case, snapshot_json};
use super::search_test_fixture::search_fixture_book;
use crate::app::lifecycle::set_category_exclude_from_search;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::app::search_cache::{CacheScope, SearchCorpusCache};
use crate::embeddings::repository::write_test_sidecars;
use crate::model::ObjectType;
use crate::search::sqlite_index::SQLITE_SEARCH_DB;
use crate::storage::{layout, Book, NoteStore};

const SEQUENCE_FIXTURE_NOTE_COUNT: usize = 40;
const LOCKED_NOTE_MARKER: &str = "zebracornlockmarker";

fn copy_book_without_derived(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_name() == layout::derived_dir(Path::new("")).as_os_str() {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy_book_without_derived(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Every golden case through `shared_cache` must match a fresh cache over a fresh index.
fn assert_incremental_matches_fresh(book: &Book, shared_cache: &SearchCorpusCache, step: &str) {
    let fresh_dir = tempfile::tempdir().unwrap();
    copy_book_without_derived(&book.root, fresh_dir.path());
    let fresh_book = Book::open(fresh_dir.path()).unwrap();
    let fresh_cache = SearchCorpusCache::default();
    for case in golden_cases() {
        let incremental = run_case(book, shared_cache, &case);
        let fresh = run_case(&fresh_book, &fresh_cache, &case);
        assert_eq!(
            snapshot_json(std::slice::from_ref(&incremental)),
            snapshot_json(std::slice::from_ref(&fresh)),
            "after {step}: case {:?} differs from a fresh index",
            case.name
        );
    }
}

fn indexed_note_ids(book: &Book) -> Vec<String> {
    let connection =
        rusqlite::Connection::open(layout::derived_dir(&book.root).join(SQLITE_SEARCH_DB)).unwrap();
    let mut statement = connection.prepare("SELECT note_id FROM notes").unwrap();
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

fn index_file_contains(book: &Book, needle: &str) -> bool {
    let bytes = std::fs::read(layout::derived_dir(&book.root).join(SQLITE_SEARCH_DB)).unwrap();
    bytes
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn incremental_index_matches_a_fresh_index_through_a_sequence_of_changes() {
    let fixture = search_fixture_book(SEQUENCE_FIXTURE_NOTE_COUNT);
    let book = &fixture.book;
    let cache = SearchCorpusCache::default();
    assert_incremental_matches_fresh(book, &cache, "the first search");

    let mut created = book.new_note(ObjectType::Note, "Compost tea").unwrap();
    created.body = format!("garden compost soil watering {LOCKED_NOTE_MARKER}");
    book.save_note(&created).unwrap();
    write_test_sidecars(book, std::slice::from_ref(&created));
    cache.invalidate(CacheScope::note(&created.id));
    assert_incremental_matches_fresh(book, &cache, "creating a note");
    assert!(index_file_contains(book, LOCKED_NOTE_MARKER));

    let edited_id = &fixture.note_ids[1];
    let mut edited = book.store.read_note(edited_id).unwrap();
    edited.body.push_str("\n\nkitchen breaker panel inspection");
    book.save_note(&edited).unwrap();
    assert_incremental_matches_fresh(book, &cache, "editing a note (stale sidecar)");

    write_test_sidecars(book, std::slice::from_ref(&edited));
    cache.invalidate(CacheScope::note(edited_id));
    assert_incremental_matches_fresh(book, &cache, "re-embedding the edited note");

    book.delete_note(&fixture.note_ids[2]).unwrap();
    assert_incremental_matches_fresh(book, &cache, "deleting a note");

    set_category_exclude_from_search(book, "plumbing", true).unwrap();
    assert_incremental_matches_fresh(book, &cache, "excluding a category");
    let plumbing_ids: Vec<String> = book
        .store
        .read_all_notes()
        .unwrap()
        .into_iter()
        .filter(|note| {
            note.categories
                .iter()
                .any(|category| category == "plumbing")
        })
        .map(|note| note.id.to_string())
        .collect();
    assert!(!plumbing_ids.is_empty());
    let indexed = indexed_note_ids(book);
    assert!(plumbing_ids.iter().all(|id| !indexed.contains(id)));

    let key = set_book_pin(book, "1234", None).unwrap();
    set_note_pin_locked(book, created.id.as_str(), true, &key).unwrap();
    cache.invalidate(CacheScope::All);
    assert_incremental_matches_fresh(book, &cache, "PIN-locking a note");
    assert!(!indexed_note_ids(book).contains(&created.id.to_string()));
    assert!(!index_file_contains(book, LOCKED_NOTE_MARKER));
}
