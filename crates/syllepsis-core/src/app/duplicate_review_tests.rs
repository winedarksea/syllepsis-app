//! The duplicate review queue: dismissal round trips (and their return on edit), the
//! already-linked filter and Link action, gating of every path, merge target choice, and the
//! dismissal clean-up on purge, delete, PIN-lock and git publish.

use super::*;
use crate::app::commands::{create_note, delete_note, update_note};
use crate::app::lifecycle::{purge_all_trash, request_deletion, set_note_hidden};
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::model::ObjectType;
use crate::search::DuplicateKind;
use crate::storage::{layout, NoteStore};

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Review").unwrap();
    (dir, book)
}

fn note_with_body(book: &Book, title: &str, body: &str) -> String {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    update_note(book, note).unwrap().id
}

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn edit_body(book: &Book, id: &str, body: &str) {
    let mut note = stored(book, id);
    note.body = body.into();
    book.save_note(&note).unwrap();
}

/// A diagnostics pair as the scan would report it (`a` the lower ulid).
fn pair(book: &Book, first: &str, second: &str, direction: PairDirection) -> DuplicatePair {
    let (first, second) = (stored(book, first), stored(book, second));
    let (a, b) = if first.id.ulid() <= second.id.ulid() {
        (first, second)
    } else {
        (second, first)
    };
    DuplicatePair {
        a_id: a.id.to_string(),
        a_title: a.title.clone(),
        b_id: b.id.to_string(),
        b_title: b.title.clone(),
        similarity: 0.9,
        kind: if direction == PairDirection::Mutual {
            DuplicateKind::NearDuplicate
        } else {
            DuplicateKind::Containment
        },
        score: 0.9,
        direction,
    }
}

fn queue(book: &Book, pairs: Vec<DuplicatePair>) -> Vec<DuplicateReviewPair> {
    duplicate_review_queue(book, &BookPositionIndex::default(), pairs).unwrap()
}

fn dismissal_file_count(book: &Book) -> usize {
    match std::fs::read_dir(layout::duplicate_dismissals_dir(&book.root)) {
        Ok(entries) => entries.count(),
        Err(_) => 0,
    }
}

#[test]
fn dismissed_pair_leaves_the_queue_until_either_note_changes() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "shared paragraph");
    let second = note_with_body(&book, "Second", "shared paragraph again");
    let pairs = || vec![pair(&book, &first, &second, PairDirection::Mutual)];
    assert_eq!(queue(&book, pairs()).len(), 1);

    dismiss_duplicate_pair(&book, &second, &first).unwrap();
    assert!(queue(&book, pairs()).is_empty());
    assert_eq!(dismissal_file_count(&book), 1);

    edit_body(&book, &second, "shared paragraph, edited");
    assert_eq!(
        queue(&book, pairs()).len(),
        1,
        "an edit brings the pair back"
    );

    dismiss_duplicate_pair(&book, &first, &second).unwrap();
    assert!(queue(&book, pairs()).is_empty());
    assert_eq!(
        dismissal_file_count(&book),
        1,
        "one file per pair, rewritten"
    );
}

#[test]
fn dismissal_file_is_named_by_sorted_ulids_and_holds_both_hashes() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "one");
    let second = note_with_body(&book, "Second", "two");
    dismiss_duplicate_pair(&book, &second, &first).unwrap();
    let (first_id, second_id) = (
        NoteId::parse(&first).unwrap(),
        NoteId::parse(&second).unwrap(),
    );
    let path = layout::duplicate_dismissal_path(&book.root, &first_id, &second_id);
    assert_eq!(
        path,
        layout::duplicate_dismissal_path(&book.root, &second_id, &first_id)
    );
    let dismissal: DuplicateDismissal =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut ulids = [first_id.ulid().to_string(), second_id.ulid().to_string()];
    ulids.sort();
    assert_eq!(dismissal.notes[0].note_ulid, ulids[0]);
    assert_eq!(dismissal.notes[1].note_ulid, ulids[1]);
    assert_ne!(
        dismissal.notes[0].content_hash,
        dismissal.notes[1].content_hash
    );
    assert!(layout::is_reserved_dir(layout::REVIEW_DIR));
}

#[test]
fn unreadable_dismissal_file_shows_its_pair_instead_of_failing_the_queue() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "one");
    let second = note_with_body(&book, "Second", "two");
    dismiss_duplicate_pair(&book, &first, &second).unwrap();
    let path = layout::duplicate_dismissal_path(
        &book.root,
        &NoteId::parse(&first).unwrap(),
        &NoteId::parse(&second).unwrap(),
    );
    std::fs::write(&path, b"{ not json").unwrap();
    let pairs = vec![pair(&book, &first, &second, PairDirection::Mutual)];
    assert_eq!(queue(&book, pairs).len(), 1);
}

#[test]
fn link_appends_see_also_to_the_contained_note_and_drops_the_pair() {
    let (_dir, book) = book();
    let long = note_with_body(&book, "Long [draft]", "para one\n\npara two\n\npara three");
    let short = note_with_body(&book, "Short", "para two\n");
    let long_is_a = stored(&book, &long).id.ulid() < stored(&book, &short).id.ulid();
    let direction = if long_is_a {
        PairDirection::BInA
    } else {
        PairDirection::AInB
    };
    let pairs = || vec![pair(&book, &long, &short, direction)];
    let entry = queue(&book, pairs()).remove(0);
    assert_eq!(entry.merge_target_id, long);
    assert_eq!(entry.link_from_id, short);

    let linked = link_duplicate_pair(&book, &entry.link_from_id, &entry.merge_target_id).unwrap();
    let expected_line = format!("See also: [Long \\[draft\\]](syllepsis://note/{long})");
    assert_eq!(linked.body, format!("para two\n\n{expected_line}\n"));
    assert_eq!(stored(&book, &short).body, linked.body);
    assert!(
        queue(&book, pairs()).is_empty(),
        "linked notes leave the queue"
    );

    let again = link_duplicate_pair(&book, &short, &long).unwrap();
    assert_eq!(again.body, linked.body, "linking twice adds nothing");
}

#[test]
fn a_link_with_a_stale_slug_in_either_direction_counts_as_linked() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "one");
    let first_ulid = stored(&book, &first).id.ulid().to_string();
    let second = note_with_body(
        &book,
        "Second",
        &format!("see [old](syllepsis://note/note-old-title-{first_ulid}#part)"),
    );
    let pairs = vec![pair(&book, &first, &second, PairDirection::Mutual)];
    assert!(queue(&book, pairs).is_empty());
}

#[test]
fn mutual_pair_keeps_the_longer_note_as_merge_target() {
    let (_dir, book) = book();
    let shorter = note_with_body(&book, "Shorter", "abc");
    let longer = note_with_body(&book, "Longer", "abcdef ghi");
    let entry = queue(
        &book,
        vec![pair(&book, &shorter, &longer, PairDirection::Mutual)],
    )
    .remove(0);
    assert_eq!(entry.merge_target_id, longer);
    assert_eq!(entry.link_from_id, shorter);
}

#[test]
fn gated_notes_never_appear_and_actions_on_them_are_refused_as_not_found() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "one");
    let hidden = note_with_body(&book, "Hidden", "two");
    let pairs = vec![pair(&book, &first, &hidden, PairDirection::Mutual)];
    set_note_hidden(&book, &hidden, true).unwrap();

    assert!(queue(&book, pairs).is_empty());
    assert!(matches!(
        dismiss_duplicate_pair(&book, &first, &hidden),
        Err(CoreError::NotFound(_))
    ));
    let body_before = stored(&book, &first).body;
    assert!(matches!(
        link_duplicate_pair(&book, &first, &hidden),
        Err(CoreError::NotFound(_))
    ));
    assert!(matches!(
        link_duplicate_pair(&book, &hidden, &first),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(stored(&book, &first).body, body_before);
    assert_eq!(dismissal_file_count(&book), 0);
}

#[test]
fn pin_locked_notes_are_refused_by_link_and_dismiss() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let plain = note_with_body(&book, "Plain", "one");
    let locked = note_with_body(&book, "Locked", "two");
    set_note_pin_locked(&book, &locked, true, &key).unwrap();
    let ciphertext_before = stored(&book, &locked).body;

    assert!(link_duplicate_pair(&book, &plain, &locked).is_err());
    assert!(link_duplicate_pair(&book, &locked, &plain).is_err());
    assert!(dismiss_duplicate_pair(&book, &plain, &locked).is_err());
    assert_eq!(stored(&book, &locked).body, ciphertext_before);
    assert_eq!(stored(&book, &plain).body, "one");
}

#[test]
fn pin_locking_either_note_deletes_its_dismissals() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let first = note_with_body(&book, "First", "one");
    let second = note_with_body(&book, "Second", "two");
    let third = note_with_body(&book, "Third", "three");
    dismiss_duplicate_pair(&book, &first, &second).unwrap();
    dismiss_duplicate_pair(&book, &second, &third).unwrap();
    dismiss_duplicate_pair(&book, &first, &third).unwrap();

    set_note_pin_locked(&book, &second, true, &key).unwrap();
    assert_eq!(dismissal_file_count(&book), 1, "only first/third is left");
}

#[test]
fn purging_or_deleting_a_note_deletes_its_dismissals() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "one");
    let second = note_with_body(&book, "Second", "two");
    let third = note_with_body(&book, "Third", "three");
    dismiss_duplicate_pair(&book, &first, &second).unwrap();
    dismiss_duplicate_pair(&book, &second, &third).unwrap();
    dismiss_duplicate_pair(&book, &first, &third).unwrap();

    request_deletion(&book, &second).unwrap();
    purge_all_trash(&book).unwrap();
    assert_eq!(dismissal_file_count(&book), 1);

    delete_note(&book, &third).unwrap();
    assert_eq!(dismissal_file_count(&book), 0);
}

#[test]
fn git_publish_withholds_every_review_file() {
    let (_dir, book) = book();
    let first = note_with_body(&book, "First", "one");
    let second = note_with_body(&book, "Second", "two");
    dismiss_duplicate_pair(&book, &first, &second).unwrap();
    let path = layout::duplicate_dismissal_path(
        &book.root,
        &NoteId::parse(&first).unwrap(),
        &NoteId::parse(&second).unwrap(),
    );
    let relative = path
        .strip_prefix(&book.root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/");

    let withheld = crate::app::git::privacy::git_withheld_paths(&book, "publish").unwrap();
    assert!(withheld.contains(&relative), "{withheld:?}");
}

#[test]
fn link_never_writes_a_publish_withheld_title_into_a_published_note() {
    let (_dir, book) = book();
    let public_long = note_with_body(&book, "Public long", "para one\n\npara two");
    let withheld_short = note_with_body(&book, "Secret title", "para two");
    crate::app::lifecycle::set_note_exclude_from_publish(&book, &withheld_short, true).unwrap();
    let long_is_a =
        stored(&book, &public_long).id.ulid() < stored(&book, &withheld_short).id.ulid();
    let direction = if long_is_a {
        PairDirection::BInA
    } else {
        PairDirection::AInB
    };

    // The contained note would normally get the link; here it is withheld, so it still does
    // (writing into the withheld note leaks nothing).
    let entry = queue(
        &book,
        vec![pair(&book, &public_long, &withheld_short, direction)],
    )
    .remove(0);
    assert_eq!(entry.merge_target_id, public_long);
    assert_eq!(entry.link_from_id, withheld_short);

    // Asked to link the other way (public -> withheld), the link is written into the withheld note.
    let written = link_duplicate_pair(&book, &public_long, &withheld_short).unwrap();
    assert_eq!(written.id, withheld_short);
    assert_eq!(stored(&book, &public_long).body, "para one\n\npara two");
    assert!(stored(&book, &withheld_short)
        .body
        .contains(&format!("(syllepsis://note/{public_long})")));
}

#[test]
fn queue_flips_the_link_when_the_container_is_publish_withheld() {
    let (_dir, book) = book();
    let withheld_long = note_with_body(&book, "Secret long", "para one\n\npara two");
    let public_short = note_with_body(&book, "Public short", "para two");
    crate::app::lifecycle::set_note_exclude_from_publish(&book, &withheld_long, true).unwrap();
    let long_is_a =
        stored(&book, &withheld_long).id.ulid() < stored(&book, &public_short).id.ulid();
    let direction = if long_is_a {
        PairDirection::BInA
    } else {
        PairDirection::AInB
    };
    let entry = queue(
        &book,
        vec![pair(&book, &withheld_long, &public_short, direction)],
    )
    .remove(0);
    assert_eq!(
        entry.merge_target_id, withheld_long,
        "the merge target is unchanged"
    );
    assert_eq!(
        entry.link_from_id, withheld_long,
        "the link goes into the withheld note"
    );
}

#[test]
fn scanned_containment_pair_reaches_the_queue_with_positions_and_leaves_on_dismiss() {
    use crate::app::search_cache::{CacheScope, SearchCorpusCache};
    use crate::embeddings::repository::write_test_sidecars;
    use crate::model::{Category, PriorEdge};
    use crate::search::overlap_test_support::body_of_paragraphs;

    let (_dir, book) = book();
    let mut kitchen = Category::new("kitchen");
    kitchen.long_name = "Kitchen".into();
    book.store.write_category(&kitchen).unwrap();
    let cache = SearchCorpusCache::default();
    let mut long = book.new_note(ObjectType::Note, "Long").unwrap();
    long.body = body_of_paragraphs(0..30);
    long.prior = Some(PriorEdge::starts_category("kitchen"));
    book.save_note(&long).unwrap();
    let mut short = book.new_note(ObjectType::Note, "Short").unwrap();
    short.body = body_of_paragraphs([20, 21, 22]);
    book.save_note(&short).unwrap();
    write_test_sidecars(&book, &[long.clone(), short.clone()]);
    cache.invalidate(CacheScope::All);

    let scanned_queue = || {
        let duplicates = cache.embedding_diagnostics(&book).unwrap().duplicates;
        let positions = cache.book_positions(&book).unwrap();
        duplicate_review_queue(&book, &positions, duplicates).unwrap()
    };
    let entries = scanned_queue();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let entry = &entries[0];
    assert_eq!(entry.merge_target_id, long.id.to_string());
    assert_eq!(entry.link_from_id, short.id.to_string());
    let long_position = if entry.pair.a_id == long.id.to_string() {
        &entry.a_position
    } else {
        &entry.b_position
    };
    assert_eq!(
        long_position.as_ref().unwrap().chapter_path,
        vec!["Kitchen".to_string()]
    );

    dismiss_duplicate_pair(&book, short.id.as_str(), long.id.as_str()).unwrap();
    assert!(scanned_queue().is_empty());
}
