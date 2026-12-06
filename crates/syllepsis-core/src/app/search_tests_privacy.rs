//! Privacy regressions: locked/excluded/purged notes never reach (or linger in) the search index.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::lifecycle::request_deletion;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::id::NoteId;
use crate::model::ObjectType;
use crate::storage::Book;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn search_sqlite_bytes(book: &Book) -> Vec<u8> {
    let path = layout::derived_dir(&book.root).join("search.sqlite");
    let mut bytes = std::fs::read(path).unwrap();
    // A rollback journal or WAL left beside the database would also hold page images.
    for suffix in ["search.sqlite-journal", "search.sqlite-wal"] {
        if let Ok(extra) = std::fs::read(layout::derived_dir(&book.root).join(suffix)) {
            bytes.extend(extra);
        }
    }
    bytes
}

fn contains_bytes(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

fn visibility_filter(visibility: NoteVisibility) -> SearchFilter {
    SearchFilter {
        visibility,
        ..Default::default()
    }
}

#[test]
fn archived_and_trash_modes_never_index_pin_locked_notes() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();

    let mut archived = create_note(&book, ObjectType::Note, "Archived locked", None).unwrap();
    archived.body = "archived ciphertext candidate".into();
    archived.metadata.lifecycle.archived = true;
    let archived = update_note(&book, archived).unwrap();
    set_note_pin_locked(&book, archived.id.as_str(), true, &key).unwrap();

    let mut trashed = create_note(&book, ObjectType::Note, "Trashed locked", None).unwrap();
    trashed.body = "trashed ciphertext candidate".into();
    let trashed = update_note(&book, trashed).unwrap();
    set_note_pin_locked(&book, trashed.id.as_str(), true, &key).unwrap();
    request_deletion(&book, &trashed.id).unwrap();

    for visibility in [NoteVisibility::Archived, NoteVisibility::Trash] {
        let notes =
            searchable_notes(&book, visibility, &category_privacy_flags(&book).unwrap()).unwrap();
        assert!(
            notes.iter().all(|note| !note.is_pin_locked()),
            "{visibility:?} corpus contains a PIN-locked note"
        );
        search(
            &book,
            &SearchCorpusCache::default(),
            "locked",
            &visibility_filter(visibility),
        )
        .unwrap();
        let index = SqliteSearchIndex::open(&layout::derived_dir(&book.root)).unwrap();
        assert_eq!(index.persisted_note_count().unwrap(), 0);
    }
}

#[test]
fn purge_note_from_index_scrubs_plaintext_from_the_sqlite_file() {
    let (_d, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "Diary", None).unwrap();
    note.body = "zebracornsecret appears only here".into();
    let note = update_note(&book, note).unwrap();
    search(
        &book,
        &SearchCorpusCache::default(),
        "zebracornsecret",
        &SearchFilter::default(),
    )
    .unwrap();
    assert!(contains_bytes(
        &search_sqlite_bytes(&book),
        "zebracornsecret"
    ));

    purge_note_from_index(&book, &NoteId::parse(&note.id).unwrap()).unwrap();

    let index = SqliteSearchIndex::open(&layout::derived_dir(&book.root)).unwrap();
    assert_eq!(index.persisted_note_count().unwrap(), 0);
    drop(index);
    assert!(!contains_bytes(
        &search_sqlite_bytes(&book),
        "zebracornsecret"
    ));
}

#[test]
fn prune_drops_rows_for_locked_excluded_and_deleted_notes() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut ids = Vec::new();
    for (title, body) in [
        ("Keep", "keepword shared"),
        ("Lock", "lockword shared"),
        ("Exclude", "excludeword shared"),
        ("Delete", "deleteword shared"),
    ] {
        let mut note = create_note(&book, ObjectType::Note, title, None).unwrap();
        note.body = body.into();
        ids.push(NoteId::parse(&update_note(&book, note).unwrap().id).unwrap());
    }
    search(
        &book,
        &SearchCorpusCache::default(),
        "shared",
        &SearchFilter::default(),
    )
    .unwrap();

    set_note_pin_locked(&book, ids[1].as_str(), true, &key).unwrap();
    let mut excluded = book.store.read_note(&ids[2]).unwrap();
    excluded.metadata.lifecycle.exclude_from_search = true;
    book.save_note(&excluded).unwrap();
    book.delete_note(&ids[3]).unwrap();

    let removed = prune_unsearchable_index_rows(&book).unwrap();
    // Locking already purged its own row; the prune catches the out-of-band exclude and delete.
    assert_eq!(removed, 2);

    let index = SqliteSearchIndex::open(&layout::derived_dir(&book.root)).unwrap();
    assert_eq!(index.persisted_note_count().unwrap(), 1);
    drop(index);
    let bytes = search_sqlite_bytes(&book);
    assert!(contains_bytes(&bytes, "keepword"));
    for word in ["lockword", "excludeword", "deleteword"] {
        assert!(!contains_bytes(&bytes, word), "{word} survived the prune");
    }
}

#[test]
fn prune_without_an_index_file_creates_nothing() {
    let (_d, book) = book();
    assert_eq!(prune_unsearchable_index_rows(&book).unwrap(), 0);
    assert!(!layout::derived_dir(&book.root)
        .join("search.sqlite")
        .exists());
}

#[test]
fn rebuild_after_exclusion_scrubs_the_excluded_note_text() {
    let (_d, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "Soon excluded", None).unwrap();
    note.body = "quokkaplaintext body".into();
    let mut note = update_note(&book, note).unwrap();
    search(
        &book,
        &SearchCorpusCache::default(),
        "quokkaplaintext",
        &SearchFilter::default(),
    )
    .unwrap();

    note.metadata.lifecycle.exclude_from_search = true;
    update_note(&book, note).unwrap();
    search(
        &book,
        &SearchCorpusCache::default(),
        "anything",
        &SearchFilter::default(),
    )
    .unwrap();

    assert!(!contains_bytes(
        &search_sqlite_bytes(&book),
        "quokkaplaintext"
    ));
}

/// Indexes a note whose body holds `marker`, and confirms the marker reached `search.sqlite`.
fn indexed_note_with_marker(book: &Book, marker: &str) -> String {
    let mut note = create_note(book, ObjectType::Note, "Marker", None).unwrap();
    note.body = format!("{marker} appears only here");
    let note = update_note(book, note).unwrap();
    search(
        book,
        &SearchCorpusCache::default(),
        marker,
        &SearchFilter::default(),
    )
    .unwrap();
    assert!(contains_bytes(&search_sqlite_bytes(book), marker));
    note.id
}

#[test]
fn locking_a_note_scrubs_its_plaintext_from_the_index_immediately() {
    let (_d, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let id = indexed_note_with_marker(&book, "lockmarkerqx");

    set_note_pin_locked(&book, &id, true, &key).unwrap();

    assert!(!contains_bytes(&search_sqlite_bytes(&book), "lockmarkerqx"));
}

#[test]
fn excluding_or_privatizing_a_note_scrubs_its_plaintext_immediately() {
    let (_d, book) = book();
    let excluded = indexed_note_with_marker(&book, "excludemarkerqx");
    let private = indexed_note_with_marker(&book, "privatemarkerqx");

    crate::app::lifecycle::set_note_exclude_from_search(&book, &excluded, true).unwrap();
    crate::app::lifecycle::set_note_private(&book, &private, true).unwrap();

    let bytes = search_sqlite_bytes(&book);
    assert!(!contains_bytes(&bytes, "excludemarkerqx"));
    assert!(!contains_bytes(&bytes, "privatemarkerqx"));
}

#[test]
fn purging_trash_scrubs_the_purged_note_from_the_index() {
    let (_d, book) = book();
    let id = indexed_note_with_marker(&book, "trashmarkerqx");
    request_deletion(&book, &id).unwrap();

    crate::app::lifecycle::purge_all_trash(&book).unwrap();

    assert!(!contains_bytes(
        &search_sqlite_bytes(&book),
        "trashmarkerqx"
    ));
}
