//! Possible repeats through the cache: mostly-contained wording counts, new wording does not,
//! and a note outside the gated corpus neither is flagged nor makes another note a repeat.

use super::*;
use crate::app::lifecycle::set_note_hidden;
use crate::app::search_cache::test_support::save_embedded_note;
use crate::model::ObjectType;
use crate::search::overlap_test_support::body_of_paragraphs;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Repeats").unwrap();
    (dir, book)
}

fn add_note(book: &Book, cache: &SearchCorpusCache, title: &str, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.to_string();
    save_embedded_note(book, cache, &note);
    note
}

#[test]
fn mostly_contained_wording_is_a_possible_repeat_and_new_wording_is_not() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let journal = add_note(&book, &cache, "Journal", &body_of_paragraphs(0..20));
    let repeat = add_note(&book, &cache, "Trial 5", &body_of_paragraphs([5, 6]));
    let fresh = add_note(&book, &cache, "Trial 300", &body_of_paragraphs(300..302));

    let repeats = cache
        .possible_repeats(&book, &[repeat.id.ulid(), fresh.id.ulid()])
        .unwrap();
    assert_eq!(repeats.len(), 1);
    let pair = &repeats[repeat.id.ulid()];
    assert_eq!(pair.repeat.id, repeat.id);
    assert_eq!(pair.holder.id, journal.id);
}

#[test]
fn a_hidden_container_does_not_make_an_imported_note_a_repeat() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let journal = add_note(&book, &cache, "Journal", &body_of_paragraphs(0..20));
    let repeat = add_note(&book, &cache, "Trial 5", &body_of_paragraphs([5, 6]));
    set_note_hidden(&book, journal.id.as_str(), true).unwrap();
    cache.invalidate(crate::app::search_cache::CacheScope::note(&journal.id));

    let repeats = cache.possible_repeats(&book, &[repeat.id.ulid()]).unwrap();
    assert!(repeats.is_empty());
}
