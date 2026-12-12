//! Category-level `exclude_from_search` / `hide_tagged_notes` must keep a note out of the search
//! corpus and the on-disk index even though the note's own flags are untouched. The category-only
//! `hidden` drops just the category from the facets.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::lifecycle::{
    set_category_exclude_from_search, set_category_hidden, set_category_hide_tagged_notes,
    set_category_private,
};
use crate::id::NoteId;
use crate::model::{Category, ObjectType};
use crate::search::index_file_test_support::search_index_file_contains;
use crate::storage::Book;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn add_note(book: &Book, title: &str, body: &str, categories: &[&str]) -> String {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.to_string();
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    update_note(book, note).unwrap().id
}

fn hit_titles(book: &Book, query: &str, visibility: NoteVisibility) -> Vec<String> {
    let filter = SearchFilter {
        visibility,
        ..Default::default()
    };
    search(book, &SearchCorpusCache::default(), query, &filter)
        .unwrap()
        .hits
        .into_iter()
        .map(|hit| hit.title)
        .collect()
}

fn indexed_note_count(book: &Book) -> usize {
    SqliteSearchIndex::open(&layout::derived_dir(&book.root))
        .unwrap()
        .persisted_note_count()
        .unwrap()
}

#[test]
fn category_excluded_from_search_drops_its_notes_from_search_and_the_index() {
    let (_d, book) = book();
    add_note(&book, "Kept", "lanternword garden", &["garden"]);
    add_note(&book, "Entry", "lanternword journal", &["journal"]);
    assert_eq!(
        hit_titles(&book, "lanternword", NoteVisibility::Active).len(),
        2
    );
    assert_eq!(indexed_note_count(&book), 2);

    set_category_exclude_from_search(&book, "journal", true).unwrap();
    // The toggle's prune must already have dropped the row, before any new search runs.
    assert_eq!(indexed_note_count(&book), 1);

    assert_eq!(
        hit_titles(&book, "lanternword", NoteVisibility::Active),
        vec!["Kept".to_string()]
    );
    assert_eq!(indexed_note_count(&book), 1);
}

#[test]
fn subcategory_of_an_excluded_category_is_excluded_too() {
    let (_d, book) = book();
    let mut dreams = Category::new("dreams");
    dreams.parent = Some("journal".to_string());
    book.store.write_category(&dreams).unwrap();
    add_note(&book, "Dream", "lanternword dream", &["dreams"]);
    set_category_exclude_from_search(&book, "journal", true).unwrap();

    assert!(hit_titles(&book, "lanternword", NoteVisibility::Active).is_empty());
    assert_eq!(indexed_note_count(&book), 0);
}

#[test]
fn private_category_notes_are_absent_from_every_search_mode() {
    let (_d, book) = book();
    add_note(&book, "Diary", "lanternword diary", &["diary"]);
    set_category_private(&book, "diary", true).unwrap();
    for visibility in [
        NoteVisibility::Active,
        NoteVisibility::Archived,
        NoteVisibility::Trash,
        NoteVisibility::Hidden,
    ] {
        assert!(
            hit_titles(&book, "lanternword", visibility).is_empty(),
            "{visibility:?} search returned a private-category note"
        );
    }
    assert_eq!(indexed_note_count(&book), 0);
}

#[test]
fn note_hiding_category_notes_are_absent_from_every_search_mode() {
    let (_d, book) = book();
    add_note(&book, "Secret", "lanternword secret", &["vault"]);
    set_category_hide_tagged_notes(&book, "vault", true).unwrap();

    for visibility in [NoteVisibility::Active, NoteVisibility::Hidden] {
        assert!(
            hit_titles(&book, "lanternword", visibility).is_empty(),
            "{visibility:?}"
        );
    }
}

#[test]
fn hiding_tagged_notes_scrubs_their_plaintext_and_sidecars_immediately() {
    let (_d, book) = book();
    let secret_id = add_note(&book, "Secret", "hidemarkerqx vault", &["vault"]);
    search(
        &book,
        &SearchCorpusCache::default(),
        "hidemarkerqx",
        &SearchFilter::default(),
    )
    .unwrap();
    assert!(search_index_file_contains(
        &layout::derived_dir(&book.root),
        "hidemarkerqx"
    ));
    let notes = book.store.read_all_notes().unwrap();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    let sidecar = layout::embedding_sidecar_path(&book.root, &NoteId::parse(&secret_id).unwrap());
    assert!(sidecar.exists());

    set_category_hide_tagged_notes(&book, "vault", true).unwrap();

    assert!(!search_index_file_contains(
        &layout::derived_dir(&book.root),
        "hidemarkerqx"
    ));
    assert!(!sidecar.exists());
}

#[test]
fn saving_a_note_into_a_withholding_category_scrubs_its_index_rows() {
    let (_d, book) = book();
    set_category_hide_tagged_notes(&book, "vault", true).unwrap();
    set_category_exclude_from_search(&book, "journal", true).unwrap();
    for (marker, category) in [("vaultmarkerqx", "vault"), ("journalmarkerqx", "journal")] {
        let id = add_note(&book, "Moving", &format!("{marker} body"), &["garden"]);
        search(
            &book,
            &SearchCorpusCache::default(),
            marker,
            &SearchFilter::default(),
        )
        .unwrap();
        assert!(search_index_file_contains(
            &layout::derived_dir(&book.root),
            marker
        ));

        let mut note = crate::app::commands::get_note(&book, &id).unwrap();
        note.categories.push(category.to_string());
        update_note(&book, note).unwrap();

        assert!(
            !search_index_file_contains(&layout::derived_dir(&book.root), marker),
            "{category}"
        );
    }
}

#[test]
fn category_only_hidden_category_leaves_the_facets_but_its_notes_still_match() {
    let (_d, book) = book();
    add_note(&book, "Draft", "lanternword draft", &["drafts", "garden"]);
    set_category_hidden(&book, "drafts", true).unwrap();

    let results = search(
        &book,
        &SearchCorpusCache::default(),
        "lanternword",
        &SearchFilter::default(),
    )
    .unwrap();
    assert_eq!(results.hits.len(), 1);
    assert!(results
        .facets
        .iter()
        .all(|facet| facet.category != "drafts"));
    assert!(results
        .facets
        .iter()
        .any(|facet| facet.category == "garden"));
}

#[test]
fn prune_drops_rows_of_notes_newly_excluded_through_their_category() {
    let (_d, book) = book();
    add_note(&book, "Entry", "lanternword journal", &["journal"]);
    search(
        &book,
        &SearchCorpusCache::default(),
        "lanternword",
        &SearchFilter::default(),
    )
    .unwrap();
    assert_eq!(indexed_note_count(&book), 1);

    // Flag the category out of band (e.g. a synced category file), then self-heal.
    let mut journal = Category::new("journal");
    journal.exclude_from_search = true;
    book.store.write_category(&journal).unwrap();

    assert_eq!(prune_unsearchable_index_rows(&book).unwrap(), 1);
    assert_eq!(indexed_note_count(&book), 0);
}

#[test]
fn corrupt_hidden_category_file_keeps_its_notes_out_of_search_and_the_index() {
    let (_d, book) = book();
    add_note(&book, "Kept", "lanternword garden", &["garden"]);
    add_note(&book, "Secret", "lanternword vault", &["vault"]);
    let mut annex = Category::new("annex");
    annex.parent = Some("vault".to_string());
    book.store.write_category(&annex).unwrap();
    add_note(&book, "Annex", "lanternword annex", &["annex"]);
    set_category_hide_tagged_notes(&book, "vault", true).unwrap();
    // A bad sync merge leaves conflict markers: the `hidden` flag can no longer be read.
    let vault_path = layout::categories_dir(&book.root).join("vault.md");
    std::fs::write(&vault_path, "<<<<<<< ours\n---\nname: [unclosed\n---\n").unwrap();

    assert_eq!(
        hit_titles(&book, "lanternword", NoteVisibility::Active),
        vec!["Kept".to_string()]
    );
    assert_eq!(indexed_note_count(&book), 1);
    // Not even the Hidden view searches them: the category may also be excluded from search.
    assert!(hit_titles(&book, "lanternword", NoteVisibility::Hidden).is_empty());
    let corpus_titles: Vec<String> = searchable_notes(
        &book,
        NoteVisibility::Active,
        &category_privacy_flags(&book).unwrap(),
    )
    .unwrap()
    .into_iter()
    .map(|note| note.title)
    .collect();
    assert_eq!(corpus_titles, vec!["Kept".to_string()]);

    // Readable again: the notes return without any other action.
    std::fs::remove_file(&vault_path).unwrap();
    assert_eq!(
        hit_titles(&book, "lanternword", NoteVisibility::Active).len(),
        3
    );
}

#[test]
fn category_embedding_stats_leaves_out_a_note_hidden_by_another_category() {
    let (_d, book) = book();
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    book.store.write_category(&Category::new("vault")).unwrap();
    add_note(&book, "Stove", "open recipe", &["kitchen"]);
    add_note(&book, "Diary", "secret recipe", &["kitchen", "vault"]);
    assert_eq!(
        category_embedding_stats(&book, "kitchen")
            .unwrap()
            .total_notes,
        2
    );

    set_category_hide_tagged_notes(&book, "vault", true).unwrap();

    assert_eq!(
        category_embedding_stats(&book, "kitchen")
            .unwrap()
            .total_notes,
        1
    );
}
