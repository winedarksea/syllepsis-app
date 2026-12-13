//! Extract a range to a linked note: no text is lost, a link replaces the moved text, and a failed
//! save rolls back like a split.

use super::*;
use crate::model::metadata::ImportBatchOrigin;
use crate::model::{LockMode, PriorKind, PriorRef};
use crate::note_links::{linked_note_ulids, note_link_markdown, ulid_tail};

const JOURNAL_BODY: &str =
    "# Trials\n\nTrial 13 went fine.\n\n## Trial 14\n\nMounting angle 30°, café test.\n\n## Trial 15\n\nDone.";
const MOVED_SECTION: &str = "## Trial 14\n\nMounting angle 30°, café test.";

fn extract_request(note: &NoteDto, body: &str, selected: &str) -> ExtractNoteRangeRequest {
    let range_start = body.find(selected).expect("selection in body");
    ExtractNoteRangeRequest {
        note_id: note.id.clone(),
        range_start,
        range_end: range_start + selected.len(),
        expected_text: selected.to_string(),
        new_title: Some("Trial 14".into()),
    }
}

#[test]
fn extract_note_range_loses_no_text_and_leaves_a_link_where_the_text_was() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    // The selection carries the paragraph breaks around the section; they stay in the original.
    let selected_with_breaks = format!("\n\n{MOVED_SECTION}\n\n");

    let outcome = extract_note_range(
        &book,
        extract_request(&note, JOURNAL_BODY, &selected_with_breaks),
    )
    .unwrap();

    let source_on_disk = stored_body(&book, &outcome.source.id);
    let extracted_on_disk = stored_body(&book, &outcome.extracted.id);
    assert_eq!(extracted_on_disk, MOVED_SECTION);
    let link = note_link_markdown("Trial 14", &outcome.extracted.id, None);
    // Both notes together hold the original exactly: the moved range came out, the link went in.
    assert_eq!(
        source_on_disk.replacen(&link, &extracted_on_disk, 1),
        JOURNAL_BODY
    );
    assert_eq!(
        source_on_disk,
        "# Trials\n\nTrial 13 went fine.\n\n".to_string() + &link + "\n\n## Trial 15\n\nDone."
    );
    assert!(linked_note_ulids(&source_on_disk)
        .contains(&ulid_tail(&outcome.extracted.id).to_lowercase()));
}

#[test]
fn extracted_note_follows_the_original_and_inherits_its_origin() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    let mut stored_note = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    stored_note.metadata.origin.import_batch = Some(ImportBatchOrigin {
        id: "field-journal-import".into(),
        ..Default::default()
    });
    book.save_note(&stored_note).unwrap();

    let outcome =
        extract_note_range(&book, extract_request(&note, JOURNAL_BODY, MOVED_SECTION)).unwrap();

    let extracted = book
        .store
        .read_note(&NoteId::parse(&outcome.extracted.id).unwrap())
        .unwrap();
    assert_eq!(extracted.title, "Trial 14");
    assert_eq!(extracted.metadata.origin, stored_note.metadata.origin);
    let prior = extracted.prior.expect("placed after the original");
    assert_eq!(prior.kind, PriorKind::NewParagraph);
    assert!(matches!(prior.target, PriorRef::Note(ref id) if id.as_str() == note.id));
}

#[test]
fn extract_refuses_a_range_whose_text_changed_and_writes_nothing() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    let mut request = extract_request(&note, JOURNAL_BODY, MOVED_SECTION);
    request.expected_text = "## Trial 14\n\nMounting angle 45°".into();

    let result = extract_note_range(&book, request);

    assert!(result.is_err(), "{result:?}");
    assert_eq!(stored_body(&book, &note.id), JOURNAL_BODY);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn extract_refuses_whitespace_only_and_split_characters() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    let whitespace = extract_request(&note, JOURNAL_BODY, "\n\n");
    assert!(extract_note_range(&book, whitespace).is_err());

    let degree_sign = JOURNAL_BODY.find('°').unwrap();
    let mid_character = ExtractNoteRangeRequest {
        note_id: note.id.clone(),
        range_start: degree_sign + 1,
        range_end: degree_sign + 2,
        expected_text: String::new(),
        new_title: None,
    };
    assert!(extract_note_range(&book, mid_character).is_err());
    assert_eq!(stored_body(&book, &note.id), JOURNAL_BODY);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn extract_from_a_fact_check_gated_note_is_refused() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    crate::app::lifecycle::set_note_lock(&book, &note.id, LockMode::FactCheckGate).unwrap();

    let result = extract_note_range(&book, extract_request(&note, JOURNAL_BODY, MOVED_SECTION));

    assert!(matches!(result, Err(CoreError::Locked(_))), "{result:?}");
    assert_eq!(stored_body(&book, &note.id), JOURNAL_BODY);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn extract_from_a_pin_locked_note_is_refused_and_writes_nothing() {
    use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
    let (_dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, &note.id, true, &key).unwrap();
    let ciphertext_before = stored_body(&book, &note.id);

    let result = extract_note_range(&book, extract_request(&note, JOURNAL_BODY, MOVED_SECTION));

    assert!(result.is_err(), "{result:?}");
    assert_eq!(stored_body(&book, &note.id), ciphertext_before);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn extract_from_an_untitled_note_without_a_new_title_uses_the_fixed_label() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "", JOURNAL_BODY);
    let mut request = extract_request(&note, JOURNAL_BODY, MOVED_SECTION);
    request.new_title = None;

    let outcome = extract_note_range(&book, request).unwrap();

    assert_eq!(
        outcome.extracted.title,
        extract::UNTITLED_SOURCE_EXTRACT_TITLE
    );
    let link = note_link_markdown(
        extract::UNTITLED_SOURCE_EXTRACT_TITLE,
        &outcome.extracted.id,
        None,
    );
    assert!(stored_body(&book, &note.id).contains(&link));
}

/// Fail the `failing_save_number`-th save (1 = the new note's filled-in save, 2 = rewriting the
/// original with its link).
fn extract_with_failing_save(failing_save_number: usize) -> (tempfile::TempDir, Book, String) {
    let (dir, book) = book();
    let note = note_with_body(&book, "Journal", JOURNAL_BODY);
    let mut save_count = 0;
    let result = extract::extract_note_range_saving_with(
        &book,
        extract_request(&note, JOURNAL_BODY, MOVED_SECTION),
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
fn extract_whose_new_note_save_fails_keeps_the_original_and_removes_the_empty_note() {
    let (_dir, book, id) = extract_with_failing_save(1);

    assert_eq!(stored_body(&book, &id), JOURNAL_BODY);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn extract_whose_original_save_fails_keeps_the_original_and_removes_the_new_note() {
    let (_dir, book, id) = extract_with_failing_save(2);

    assert_eq!(stored_body(&book, &id), JOURNAL_BODY);
    assert_eq!(book.store.read_all_notes().unwrap().len(), 1);
}
