//! Merge/split body protection (lifecycle locks, tail-text safety) and redacted neighbours.

use super::*;
use crate::model::PriorRef;

#[test]
fn merge_into_an_unlock_delay_note_is_refused_and_leaves_its_body_alone() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "protected text");
    let source = note_with_body(&book, "source", "incoming text");
    crate::app::lifecycle::set_note_lock(&book, &target.id, LockMode::UnlockDelay).unwrap();

    let result = merge_notes(
        &book,
        MergeNotesRequest {
            target_note_id: target.id.clone(),
            source_note_ids: vec![source.id.clone()],
        },
    );

    assert!(matches!(result, Err(CoreError::Locked(_))), "{result:?}");
    assert_eq!(stored_body(&book, &target.id), "protected text");
    assert_eq!(stored_body(&book, &source.id), "incoming text");
}

#[test]
fn split_of_a_fact_check_gated_note_is_refused_and_creates_no_second_note() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "gated", "first half. second half.");
    crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::FactCheckGate).unwrap();
    let note_count_before = book.store.read_all_notes().unwrap().len();

    let result = split_note(&book, split_request(&book, &note.id, 11, None));

    assert!(matches!(result, Err(CoreError::Locked(_))), "{result:?}");
    assert_eq!(stored_body(&book, &note.id), "first half. second half.");
    assert_eq!(
        book.store.read_all_notes().unwrap().len(),
        note_count_before
    );
}

/// The second note can only be created at the book root, while the first note keeps its own
/// subfolder. A read-only root therefore makes `new_note` fail before either save runs (the
/// rollback paths are covered by the injected-failure tests below); the original stays whole.
#[cfg(unix)]
#[test]
fn split_that_cannot_create_the_second_note_keeps_the_whole_original_body() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, book) = book();
    let note = note_with_body(&book, "long", "head text. tail text that must survive.");
    let note_id = NoteId::parse(&note.id).unwrap();
    let subfolder = book.root.join("chapter");
    std::fs::create_dir_all(&subfolder).unwrap();
    std::fs::rename(
        book.root.join(layout::note_filename(&note_id)),
        subfolder.join(layout::note_filename(&note_id)),
    )
    .unwrap();
    book.store.refresh().unwrap();

    let original_permissions = std::fs::metadata(&book.root).unwrap().permissions();
    std::fs::set_permissions(&book.root, std::fs::Permissions::from_mode(0o555)).unwrap();
    let result = split_note(&book, split_request(&book, &note.id, 10, None));
    std::fs::set_permissions(&book.root, original_permissions).unwrap();

    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        stored_body(&book, &note.id),
        "head text. tail text that must survive."
    );
}

#[test]
fn split_writes_both_halves_with_the_second_following_the_first() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "whole", "head text. tail text.");
    let SplitNoteOutcome { first, second, .. } = split_note(
        &book,
        split_request(&book, &note.id, 10, Some("tail".into())),
    )
    .unwrap();
    assert_eq!(stored_body(&book, &first.id), "head text.");
    assert_eq!(stored_body(&book, &second.id), "tail text.");
    assert!(matches!(
        second.prior.map(|prior| prior.target),
        Some(PriorRef::Note(prior_id)) if prior_id.as_str() == first.id
    ));
}

#[test]
fn note_neighbors_never_return_a_pin_locked_neighbours_ciphertext_summary() {
    use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    create_category(&book, Category::new("chapter")).unwrap();
    let mut first = create_note(&book, ObjectType::Note, "first", None).unwrap();
    first.prior = Some(PriorEdge::starts_category("chapter"));
    first = update_note_with_prior(&book, first).unwrap();
    let mut second = create_note(&book, ObjectType::Note, "second", None).unwrap();
    second.summary = "secret summary".into();
    second.prior = Some(PriorEdge::follows(
        NoteId::parse(&first.id).unwrap(),
        crate::model::PriorKind::NewParagraph,
    ));
    second = update_note_with_prior(&book, second).unwrap();
    set_note_pin_locked(&book, &second.id, true, &key).unwrap();
    let stored_summary = book
        .store
        .read_note(&NoteId::parse(&second.id).unwrap())
        .unwrap()
        .summary;
    assert!(
        !stored_summary.is_empty(),
        "the stored summary is ciphertext"
    );

    let next = note_neighbors(&book, &first.id).unwrap().next.unwrap();

    assert_eq!(next.id, second.id);
    assert_eq!(next.summary, "");
}

/// A direct merge/split has no proposal time to wait from, so the refusal must not promise a
/// retry time (it used to move forward on every attempt and never arrive).
#[test]
fn unlock_delay_refusal_of_a_direct_merge_promises_no_retry_time() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "target", "protected text");
    let source = note_with_body(&book, "source", "incoming text");
    crate::app::lifecycle::set_note_lock(&book, &target.id, LockMode::UnlockDelay).unwrap();
    let request = MergeNotesRequest {
        target_note_id: target.id.clone(),
        source_note_ids: vec![source.id.clone()],
    };

    let first = merge_notes(&book, request.clone()).unwrap_err().to_string();
    let second = merge_notes(&book, request).unwrap_err().to_string();

    assert_eq!(first, second);
    assert!(!first.contains("merged after"), "{first}");
    assert!(first.contains("proposal"), "{first}");
}

/// Split the "head text. tail text." note, failing the `failing_save_number`-th save (1 = the
/// second note's filled-in save, 2 = truncating the first note).
fn split_with_failing_save(failing_save_number: usize) -> (tempfile::TempDir, Book, String) {
    let (dir, book) = book();
    let note = note_with_body(&book, "whole", "head text. tail text.");
    let mut save_count = 0;
    let result = split::split_note_saving_with(
        &book,
        split_request(&book, &note.id, 10, Some("tail".into())),
        |book, note| {
            save_count += 1;
            if save_count == failing_save_number {
                return Err(CoreError::InvalidBook("injected save failure".into()));
            }
            book.save_note(note)
        },
    );
    assert!(result.is_err(), "{result:?}");
    (dir, book, note.id)
}

#[test]
fn split_whose_second_note_save_fails_keeps_the_original_and_removes_the_empty_note() {
    let (_dir, book, id) = split_with_failing_save(1);

    assert_eq!(stored_body(&book, &id), "head text. tail text.");
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn split_whose_first_note_save_fails_keeps_the_original_and_removes_the_second_note() {
    let (_dir, book, id) = split_with_failing_save(2);

    assert_eq!(stored_body(&book, &id), "head text. tail text.");
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn split_refuses_when_the_text_around_the_split_point_changed_and_writes_nothing() {
    let (_dir, book) = book();
    let previewed_body = "# Trials\n\nTrial 13.\n\n## Trial 14\n\nAngle 30.";
    let note = note_with_body(&book, "Journal", previewed_body);
    let heading_offset = previewed_body.find("## Trial 14").unwrap();
    let request = split_request(&book, &note.id, heading_offset, None);
    // Sync or an AI job rewrites the note after the dialog picked the heading's old offset.
    let changed_body = "# Trials\n\nTrial 13 went longer than planned.\n\n## Trial 14\n\nAngle 30.";
    let mut changed = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    changed.body = changed_body.into();
    book.save_note(&changed).unwrap();

    let result = split_note(&book, request);

    assert!(result.is_err(), "{result:?}");
    assert_eq!(stored_body(&book, &note.id), changed_body);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}
