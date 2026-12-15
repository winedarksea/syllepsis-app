//! Ticking one item: identity by index, the stale refusal, and the save-path guarantees.

use super::*;
use crate::app::commands::{create_note_with_options, set_note_workflow_status, CreateNoteOptions};
use crate::app::lifecycle::set_note_lock;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::model::ObjectType;
use crate::storage::layout;

const BODY: &str = "Before #rig\r\n- [x] Level\r\n- [ ] Call\r\n```\r\n- [ ] Call\r\n```\r\n\
                    - [/] Call\r\n- [-] Paint\r\nAfter\r\n";

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Ticks").unwrap();
    (dir, book)
}

fn note_with_body(book: &Book, body: &str) -> NoteDto {
    let options = CreateNoteOptions {
        body: Some(body.to_string()),
        ..CreateNoteOptions::default()
    };
    create_note_with_options(book, ObjectType::Note, "Rig", None, options).unwrap()
}

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn file_bytes(book: &Book, id: &str) -> Vec<u8> {
    std::fs::read(
        book.root
            .join(layout::note_filename(&NoteId::parse(id).unwrap())),
    )
    .unwrap()
}

fn tick(book: &Book, id: &str, index: usize, checked: bool) -> SavedChecklistItem {
    let revision = note_checklist(book, id).unwrap().revision;
    match set_checklist_item_checked(book, id, index, checked, &revision).unwrap() {
        SetChecklistItemOutcome::Saved(saved) => *saved,
        stale => panic!("unexpected {stale:?}"),
    }
}

/// The index names the visible items, so a comment above them cannot shift a tick.
#[test]
fn an_item_inside_a_comment_has_no_index_and_is_never_ticked() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Ticks").unwrap();
    let options = crate::app::commands::CreateNoteOptions {
        body: Some("%%é\n- [ ] private\n%%\n- [ ] one\n- [ ] two %%note%%\n".to_string()),
        ..Default::default()
    };
    let note = crate::app::commands::create_note_with_options(
        &book,
        crate::model::ObjectType::Note,
        "Task",
        None,
        options,
    )
    .unwrap();
    let read = note_checklist(&book, &note.id).unwrap();
    assert_eq!(read.items.len(), 2);
    let outcome = set_checklist_item_checked(&book, &note.id, 1, true, &read.revision).unwrap();
    let SetChecklistItemOutcome::Saved(saved) = outcome else {
        panic!("the checklist had not changed");
    };
    assert_eq!(
        saved.note.body,
        "%%é\n- [ ] private\n%%\n- [ ] one\n- [x] two %%note%%\n"
    );
}

#[test]
fn ticking_changes_only_the_indexed_item_among_identical_labels() {
    let (_dir, book) = book();
    let note = note_with_body(&book, BODY);
    let before = stored(&book, &note.id);

    let saved = tick(&book, &note.id, 2, true);

    assert_eq!(saved.checklist.items[1].status, NoteStatus::Open);
    assert_eq!(saved.checklist.items[2].status, NoteStatus::Done);
    let after = stored(&book, &note.id);
    assert_eq!(after.body, before.body.replace("- [/] Call", "- [x] Call"));
    assert!(after.metadata.dates.updated > before.metadata.dates.updated);
    assert_eq!(after.categories, before.categories);

    let reverted = tick(&book, &note.id, 2, false);
    assert_eq!(reverted.checklist.items[2].status, NoteStatus::Open);
    assert_eq!(reverted.checklist.progress.done, 1);
}

#[test]
fn ticking_the_last_item_leaves_the_task_status_alone() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "- [ ] only\n");
    set_note_workflow_status(&book, &note.id, Some(NoteStatus::Active), "2026-07-01").unwrap();

    let saved = tick(&book, &note.id, 0, true);

    assert_eq!(saved.checklist.progress.done, 1);
    let metadata = stored(&book, &note.id).metadata;
    assert_eq!(metadata.status, Some(NoteStatus::Active));
    assert_eq!(metadata.dates.completed, None);
}

#[test]
fn a_changed_checklist_is_a_stale_refusal_that_writes_nothing() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "- [ ] first\n- [ ] second\n");
    let read = note_checklist(&book, &note.id).unwrap();
    let mut edit = NoteDto::from_note(&stored(&book, &note.id));
    edit.body = "- [ ] new top item\n- [ ] first\n- [ ] second\n".to_string();
    update_note(&book, edit).unwrap();
    let file_before = file_bytes(&book, &note.id);

    let outcome = set_checklist_item_checked(&book, &note.id, 0, true, &read.revision).unwrap();

    match outcome {
        SetChecklistItemOutcome::StaleChecklist(current) => {
            assert_eq!(current, note_checklist(&book, &note.id).unwrap());
            assert_eq!(current.items[0].text, "new top item");
        }
        saved => panic!("unexpected {saved:?}"),
    }
    assert_eq!(file_bytes(&book, &note.id), file_before);
}

#[test]
fn text_outside_the_checklist_does_not_make_it_stale() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "Plan\n- [ ] first\n");
    let read = note_checklist(&book, &note.id).unwrap();
    let mut edit = NoteDto::from_note(&stored(&book, &note.id));
    edit.body = "A longer plan\n\n- [ ] first\nand why\n".to_string();
    update_note(&book, edit).unwrap();

    set_checklist_item_checked(&book, &note.id, 0, true, &read.revision).unwrap();
    assert_eq!(
        stored(&book, &note.id).body,
        "A longer plan\n\n- [x] first\nand why\n"
    );
}

#[test]
fn an_item_already_in_the_asked_state_is_not_rewritten() {
    let (_dir, book) = book();
    let note = note_with_body(&book, BODY);
    let file_before = file_bytes(&book, &note.id);
    assert_eq!(
        tick(&book, &note.id, 2, false).checklist.items[2].status,
        NoteStatus::Active
    );
    tick(&book, &note.id, 0, true);
    assert_eq!(file_bytes(&book, &note.id), file_before);
}

#[test]
fn cancelled_items_and_unknown_indexes_are_refused() {
    let (_dir, book) = book();
    let note = note_with_body(&book, BODY);
    let file_before = file_bytes(&book, &note.id);
    let revision = note_checklist(&book, &note.id).unwrap().revision;
    for index in [3, 4] {
        assert!(set_checklist_item_checked(&book, &note.id, index, true, &revision).is_err());
    }
    assert_eq!(file_bytes(&book, &note.id), file_before);
}

#[test]
fn locked_notes_are_refused_and_untouched() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let pin_locked = note_with_body(&book, "- [ ] secret\n");
    let revision = note_checklist(&book, &pin_locked.id).unwrap().revision;
    set_note_pin_locked(&book, &pin_locked.id, true, &key).unwrap();
    let file_before = file_bytes(&book, &pin_locked.id);
    assert!(matches!(
        note_checklist(&book, &pin_locked.id),
        Err(CoreError::PinLock(_))
    ));
    assert!(matches!(
        set_checklist_item_checked(&book, &pin_locked.id, 0, true, &revision),
        Err(CoreError::PinLock(_))
    ));
    assert_eq!(file_bytes(&book, &pin_locked.id), file_before);

    let delayed = note_with_body(&book, "- [ ] careful\n");
    set_note_lock(&book, &delayed.id, LockMode::UnlockDelay).unwrap();
    let revision = note_checklist(&book, &delayed.id).unwrap().revision;
    assert!(matches!(
        set_checklist_item_checked(&book, &delayed.id, 0, true, &revision),
        Err(CoreError::Locked(_))
    ));
    assert!(
        book.read_all_commentary_notes().unwrap().is_empty(),
        "no proposal is left behind by a refused tick"
    );
}

#[test]
fn ticking_keeps_the_crdt_sidecar_current() {
    let (_dir, book) = book();
    let note = note_with_body(&book, "- [ ] first\n");
    tick(&book, &note.id, 0, true);
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let sidecar = std::fs::read(layout::crdt_sidecar_path(
        &book.root,
        &NoteId::parse(&note.id).unwrap(),
    ))
    .unwrap();
    let document = backend.load_document(&actor, &sidecar).unwrap();
    assert_eq!(document.text(), "- [x] first\n");
}
