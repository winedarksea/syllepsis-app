//! Search, related notes and coverage through the app command surface.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::lifecycle::request_deletion;
use crate::model::NoteVisibility;
use crate::model::ObjectType;
use crate::search::SearchFilter;
use crate::storage::Book;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn add(book: &Book, title: &str, body: &str, cats: &[&str]) {
    let mut n = create_note(book, ObjectType::Note, title, None).unwrap();
    n.body = body.to_string();
    n.categories = cats.iter().map(|c| c.to_string()).collect();
    update_note(book, n).unwrap();
}

#[test]
fn search_finds_and_facets_notes() {
    let (_d, book) = book();
    add(
        &book,
        "Kitchen",
        "breaker panel and outlets",
        &["electrical"],
    );
    add(&book, "Garden", "roses and compost", &["garden"]);

    let results = search(
        &book,
        &SearchCorpusCache::default(),
        "breaker panel",
        &SearchFilter::default(),
    )
    .unwrap();
    assert_eq!(results.hits[0].title, "Kitchen");
    assert!(results.facets.iter().any(|f| f.category == "electrical"));
    assert!(layout::derived_dir(&book.root)
        .join("search.sqlite")
        .exists());
}

#[test]
fn archived_notes_are_not_searchable() {
    let (_d, book) = book();
    let mut n = create_note(&book, ObjectType::Note, "Hidden", None).unwrap();
    n.body = "breaker panel secret".into();
    n.metadata.lifecycle.archived = true;
    update_note(&book, n).unwrap();

    assert!(search(
        &book,
        &SearchCorpusCache::default(),
        "breaker panel",
        &SearchFilter::default()
    )
    .unwrap()
    .hits
    .is_empty());
}

#[test]
fn search_excluded_note_is_absent_but_stays_visible_in_lists() {
    let (_d, book) = book();
    let mut n = create_note(&book, ObjectType::Note, "Unsearchable", None).unwrap();
    n.body = "breaker panel hidden from search".into();
    n.metadata.lifecycle.exclude_from_search = true;
    let n = update_note(&book, n).unwrap();

    // Absent from search results...
    assert!(search(
        &book,
        &SearchCorpusCache::default(),
        "breaker panel",
        &SearchFilter::default()
    )
    .unwrap()
    .hits
    .is_empty());
    // ...but still listed in default views (not hidden).
    let listed = crate::app::commands::list_notes(&book).unwrap();
    assert!(listed.iter().any(|note| note.id == n.id));
}

#[test]
fn archived_and_trash_visibility_are_explicit_search_modes() {
    let (_d, book) = book();
    let mut archived = create_note(&book, ObjectType::Note, "Archived", None).unwrap();
    archived.body = "breaker panel archived".into();
    archived.metadata.lifecycle.archived = true;
    update_note(&book, archived).unwrap();

    let mut trashed = create_note(&book, ObjectType::Note, "Trashed", None).unwrap();
    trashed.body = "breaker panel trashed".into();
    let trashed = update_note(&book, trashed).unwrap();
    request_deletion(&book, &trashed.id).unwrap();

    let active = search(
        &book,
        &SearchCorpusCache::default(),
        "breaker panel",
        &SearchFilter::default(),
    )
    .unwrap();
    assert!(active.hits.is_empty());

    let archived = search(
        &book,
        &SearchCorpusCache::default(),
        "breaker panel",
        &SearchFilter {
            visibility: NoteVisibility::Archived,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(archived.hits.len(), 1);
    assert!(archived.hits[0].archived);

    let trash = search(
        &book,
        &SearchCorpusCache::default(),
        "breaker panel",
        &SearchFilter {
            visibility: NoteVisibility::Trash,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(trash.hits.len(), 1);
    assert!(trash.hits[0].marked_for_deletion_at.is_some());
}

#[test]
fn related_returns_neighbors() {
    let (_d, book) = book();
    add(
        &book,
        "Compost A",
        "compost soil greens browns garden",
        &["garden"],
    );
    add(
        &book,
        "Compost B",
        "garden compost pile soil watering",
        &["garden"],
    );
    add(&book, "Wiring", "electrical breaker panel", &["electrical"]);
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);

    // Resolve the id of Compost A.
    let hits = search(
        &book,
        &SearchCorpusCache::default(),
        "Compost A",
        &SearchFilter::default(),
    )
    .unwrap();
    let id = &hits.hits[0].note_id;
    let related = related_notes(&book, &SearchCorpusCache::default(), id).unwrap();
    assert!(related.iter().any(|r| r.title == "Compost B"));
}

#[test]
fn coverage_only_path_matches_engine_coverage() {
    let (_d, book) = book();
    add(&book, "Embedded", "compost soil garden", &["garden"]);
    add(
        &book,
        "Also embedded",
        "garden compost watering",
        &["garden"],
    );
    add(
        &book,
        "Missing vector",
        "electrical breaker panel",
        &["electrical"],
    );
    // Only write sidecars for the first two notes, leaving the third "missing".
    let notes = book.store.read_all_notes().unwrap();
    let embedded: Vec<_> = notes
        .into_iter()
        .filter(|n| n.title != "Missing vector")
        .collect();
    crate::embeddings::repository::write_test_sidecars(&book, &embedded);

    let coverage_only = embedding_coverage(&book).unwrap();
    let engine_coverage = engine_for(
        &book,
        NoteVisibility::Active,
        &category_privacy_flags(&book).unwrap(),
    )
    .unwrap()
    .1;
    assert_eq!(coverage_only, engine_coverage);
    assert_eq!(coverage_only.total_notes, 3);
    assert_eq!(coverage_only.missing_notes, 1);
}

#[test]
fn repeated_consumers_do_not_rewrite_or_recompute_note_embeddings() {
    let (_d, book) = book();
    add(&book, "Compost A", "compost soil garden", &["garden"]);
    add(&book, "Compost B", "garden compost watering", &["garden"]);
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    let paths = notes
        .iter()
        .map(|note| layout::embedding_sidecar_path(&book.root, &note.id))
        .collect::<Vec<_>>();
    let before = paths
        .iter()
        .map(std::fs::read)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();

    let first = search(
        &book,
        &SearchCorpusCache::default(),
        "compost",
        &SearchFilter::default(),
    )
    .unwrap();
    let id = first.hits[0].note_id.clone();
    let _ = search(
        &book,
        &SearchCorpusCache::default(),
        "compost",
        &SearchFilter::default(),
    )
    .unwrap();
    let _ = related_notes(&book, &SearchCorpusCache::default(), &id).unwrap();
    let _ = embedding_diagnostics(&book, &SearchCorpusCache::default()).unwrap();

    let after = paths
        .iter()
        .map(std::fs::read)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(before, after);
}

#[test]
fn prepare_search_leaves_nothing_for_the_first_query_to_build_or_sync() {
    let (_d, book) = book();
    add(
        &book,
        "Kitchen",
        "breaker panel and outlets",
        &["electrical"],
    );
    let cache = SearchCorpusCache::default();
    prepare_search(&book, &cache).unwrap();

    let snapshot = cache.engine(&book).unwrap();
    assert_eq!(snapshot.engine().lexical_index_state(), (true, false));
    let changes = cache
        .with_search_index(&book, |index| {
            index.sync_from_cached_engine(snapshot.engine(), snapshot.generation())
        })
        .unwrap();
    assert_eq!(changes, crate::search::IndexSyncChanges::default());
    let results = search(&book, &cache, "breaker", &SearchFilter::default()).unwrap();
    assert_eq!(results.hits.len(), 1);
}

#[test]
fn search_hits_carry_the_matching_passages_under_their_headings() {
    let (_d, book) = book();
    add(
        &book,
        "Journal",
        "Setup.\n\n## Trial 14\n\nA steep mounting angle.\n\n## Trial 17\n\nThe mounting angle again, with a new bracket.",
        &[],
    );
    let results = search(
        &book,
        &SearchCorpusCache::default(),
        "mounting angle",
        &SearchFilter::default(),
    )
    .unwrap();
    let passages = &results.hits[0].passages;
    assert_eq!(passages.len(), 2);
    assert_eq!(passages[0].heading.as_deref(), Some("Trial 14"));
    assert_eq!(passages[0].quote, "A steep mounting angle.");
    assert_eq!(passages[1].heading.as_deref(), Some("Trial 17"));
    assert!(passages
        .iter()
        .all(|passage| passage.match_kind == crate::search::PassageMatchKind::Literal));
}
