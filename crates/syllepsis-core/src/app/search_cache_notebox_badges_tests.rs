//! The badge index's inbound-link counts (self links, locked and trashed sources, merge
//! redirects) and its refresh through the search cache.

use super::*;
use crate::app::commands::{create_note, merge_notes, update_note, MergeNotesRequest};
use crate::model::encryption::EncryptionMeta;
use crate::model::ObjectType;
use crate::storage::NoteStore;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Badges").unwrap();
    (dir, book)
}

fn link_to(note: &Note) -> String {
    format!("[{}](syllepsis://note/{})", note.title, note.id.as_str())
}

fn saved_note(book: &Book, title: &str, body: &str) -> Note {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    let saved_id = update_note(book, note).unwrap().id;
    book.store
        .read_note(&NoteId::parse(&saved_id).unwrap())
        .unwrap()
}

fn inbound_count(index: &mut NoteboxBadgeIndex, book: &Book, note: &Note) -> usize {
    index
        .facts_for(book, &[note.id.ulid()])
        .unwrap()
        .get(note.id.ulid())
        .map(|facts| facts.inbound_link_count)
        .unwrap()
}

#[test]
fn inbound_counts_one_per_linking_note_and_skip_self_locked_and_trashed_sources() {
    let (_dir, book) = book();
    let mut target = book.new_note(ObjectType::Note, "Target").unwrap();
    target.body = "I link to myself: [me](syllepsis://note/".to_string() + target.id.as_str() + ")";
    let mut twice = book.new_note(ObjectType::Note, "Twice").unwrap();
    twice.body = format!("{} and {}", link_to(&target), link_to(&target));
    let mut locked = book.new_note(ObjectType::Note, "Locked").unwrap();
    locked.body = link_to(&target);
    locked.encryption = Some(EncryptionMeta::new("key", "nonce", "nonce"));
    let mut trashed = book.new_note(ObjectType::Note, "Trashed").unwrap();
    trashed.body = link_to(&target);
    trashed.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());

    let mut index =
        NoteboxBadgeIndex::from_all_notes(&[target.clone(), twice.clone(), locked, trashed]);
    assert_eq!(inbound_count(&mut index, &book, &target), 1);
    assert_eq!(inbound_count(&mut index, &book, &twice), 0);
}

#[test]
fn a_link_to_a_merged_note_counts_for_its_merge_target() {
    let (_dir, book) = book();
    let source = saved_note(&book, "Source", "source text");
    let target = saved_note(&book, "Target", "target text");
    let linker = saved_note(&book, "Linker", &link_to(&source));
    merge_notes(
        &book,
        MergeNotesRequest {
            target_note_id: target.id.to_string(),
            source_note_ids: vec![source.id.to_string()],
        },
    )
    .unwrap();

    let all_notes = book.store.read_all_notes().unwrap();
    let mut index = NoteboxBadgeIndex::from_all_notes(&all_notes);
    assert_eq!(inbound_count(&mut index, &book, &target), 1);
    assert_eq!(inbound_count(&mut index, &book, &linker), 0);
}

#[test]
fn badge_facts_follow_saves_through_the_search_cache() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let target = saved_note(&book, "Target", "alone");
    let mut linker = saved_note(&book, "Linker", "no links yet");
    let target_ulid = target.id.ulid();
    let facts = cache.notebox_badge_facts(&book, &[target_ulid]).unwrap();
    assert_eq!(facts[target_ulid].inbound_link_count, 0);
    assert!(!facts[target_ulid].has_categories);

    linker.body = link_to(&target);
    book.save_note(&linker).unwrap();
    let facts = cache.notebox_badge_facts(&book, &[target_ulid]).unwrap();
    assert_eq!(facts[target_ulid].inbound_link_count, 1);

    let unknown = NoteId::generate(ObjectType::Note.id_prefix(), "never existed");
    assert!(cache
        .notebox_badge_facts(&book, &[unknown.ulid()])
        .unwrap()
        .is_empty());
}

#[test]
fn orphan_ids_follow_links_categories_and_the_listed_visibilities() {
    let (_dir, book) = book();
    let cache = SearchCorpusCache::default();
    let lonely = saved_note(&book, "Lonely", "nothing points here");
    let linked = saved_note(&book, "Linked", "target");
    let linker = saved_note(&book, "Linker", &link_to(&linked));
    let mut categorized = saved_note(&book, "Categorized", "no links, but a category");
    categorized.categories = vec!["Ideas".to_string()];
    book.save_note(&categorized).unwrap();
    let mut archived = saved_note(&book, "Archived", "archived orphan");
    archived.metadata.lifecycle.archived = true;
    book.save_note(&archived).unwrap();
    let mut hidden = saved_note(&book, "Private", "private orphan");
    hidden.metadata.lifecycle.hidden = true;
    book.save_note(&hidden).unwrap();
    let mut trashed = saved_note(&book, "Trashed", "trashed orphan");
    trashed.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
    book.save_note(&trashed).unwrap();

    let ids_for = |visibilities: &[NoteVisibility]| -> Vec<String> {
        cache.notebox_orphan_note_ids(&book, visibilities).unwrap()
    };
    let active_ids = ids_for(&[NoteVisibility::Active]);
    let mut expected_active = vec![
        lonely.id.as_str().to_string(),
        linker.id.as_str().to_string(),
    ];
    expected_active.sort();
    assert_eq!(active_ids, expected_active);

    let with_archived = ids_for(&[NoteVisibility::Active, NoteVisibility::Archived]);
    assert!(with_archived.contains(&archived.id.as_str().to_string()));
    assert!(!with_archived.contains(&hidden.id.as_str().to_string()));
    assert_eq!(
        ids_for(&[NoteVisibility::Hidden]),
        vec![hidden.id.as_str().to_string()]
    );

    let everything = ids_for(&NOTEBOX_LISTED_VISIBILITIES);
    assert!(!everything.contains(&linked.id.as_str().to_string()));
    assert!(!everything.contains(&categorized.id.as_str().to_string()));
    assert!(!everything.contains(&trashed.id.as_str().to_string()));
}
