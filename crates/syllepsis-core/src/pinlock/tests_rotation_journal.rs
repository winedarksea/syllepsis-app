//! Interrupted and partially rolled-back PIN rotations are finished on the next PIN entry.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::keycheck::{load_pinlock, mint_keycheck};
use super::rotation::rotate_book_pin_observing_each_reencrypt;
use super::rotation_journal::{rotation_journal_path, PinRotationJournal};
use super::{decrypt_note, has_interrupted_rotation};
use crate::app::pinlock::{
    change_book_pin, decrypt_note_with_recovery, remove_book_pin, set_book_pin,
    set_note_pin_locked, unlock_book,
};
use crate::error::CoreError;
use crate::id::NoteId;
use crate::model::ObjectType;
use crate::storage::{layout, Book, NoteStore};

const BODIES: [&str; 3] = ["secret zero", "secret one", "secret two"];

fn book_with_locked_notes() -> (tempfile::TempDir, Book, Vec<NoteId>) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut ids = Vec::new();
    for (index, body) in BODIES.iter().enumerate() {
        let mut note = book
            .new_note(ObjectType::Note, format!("note {index}"))
            .unwrap();
        note.body = (*body).to_string();
        book.save_note(&note).unwrap();
        set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
        ids.push(note.id);
    }
    (dir, book, ids)
}

/// Run a rotation to 1234 -> 5678 that "crashes" (panics) just before re-encrypting the object at
/// `crash_before_index`, leaving disk exactly as a killed process would.
fn rotation_interrupted_before(book: &Book, crash_before_index: usize) {
    let attempts = AtomicUsize::new(0);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        rotate_book_pin_observing_each_reencrypt(
            book,
            "1234",
            "5678",
            None,
            &decrypt_note_with_recovery,
            &|_note| {
                if attempts.fetch_add(1, Ordering::SeqCst) == crash_before_index {
                    panic!("simulated crash mid-rotation");
                }
                Ok(())
            },
        )
    }));
    assert!(
        outcome.is_err(),
        "the simulated crash must interrupt the rotation"
    );
    assert!(has_interrupted_rotation(book));
}

fn assert_every_note_opens_under(book: &Book, ids: &[NoteId], pin: &str) {
    let key = unlock_book(book, pin).unwrap();
    for (id, expected) in ids.iter().zip(BODIES) {
        let stored = book.store.read_note(id).unwrap();
        assert_eq!(stored.encryption.as_ref().unwrap().key_id, key.key_id());
        assert_eq!(decrypt_note(&stored, &key).unwrap().body, expected);
    }
}

#[test]
fn an_interrupted_rotation_is_finished_when_the_old_pin_is_entered() {
    let (_dir, book, ids) = book_with_locked_notes();
    rotation_interrupted_before(&book, 1);

    let resumed_key = unlock_book(&book, "1234").expect("the old PIN must still open the book");
    assert!(!has_interrupted_rotation(&book));
    assert_eq!(
        load_pinlock(&book.root).unwrap().key_id,
        resumed_key.key_id()
    );
    assert_every_note_opens_under(&book, &ids, "5678");
}

#[test]
fn an_interrupted_rotation_is_finished_when_the_new_pin_is_entered() {
    let (_dir, book, ids) = book_with_locked_notes();
    rotation_interrupted_before(&book, 2);

    unlock_book(&book, "5678").expect("the new PIN must open the book");
    assert!(!has_interrupted_rotation(&book));
    assert_every_note_opens_under(&book, &ids, "5678");
}

#[test]
fn a_rotation_interrupted_before_any_change_is_discarded() {
    let (_dir, book, ids) = book_with_locked_notes();
    let old_key = unlock_book(&book, "1234").unwrap();
    let old_keycheck_json = std::fs::read_to_string(layout::pinlock_path(&book.root)).unwrap();
    let (new_keycheck, new_key) = mint_keycheck("5678", None).unwrap();
    PinRotationJournal::new(old_keycheck_json, &old_key, &new_keycheck, &new_key)
        .unwrap()
        .write(&book.root)
        .unwrap();

    let key = unlock_book(&book, "5678").expect("either PIN resolves the journal");
    assert_eq!(key.key_id(), old_key.key_id());
    assert!(!has_interrupted_rotation(&book));
    assert_every_note_opens_under(&book, &ids, "1234");
    assert!(unlock_book(&book, "5678").is_err());
}

#[test]
fn the_journal_is_device_local_and_holds_no_raw_key() {
    let (_dir, book, _ids) = book_with_locked_notes();
    rotation_interrupted_before(&book, 0);
    let journal_path = rotation_journal_path(&book.root);
    assert!(journal_path.starts_with(layout::sync_dir(&book.root)));
    let journal_text = std::fs::read_to_string(&journal_path).unwrap();
    let old_key = PinRotationJournal::load(&book.root)
        .unwrap()
        .unwrap()
        .unlock_both_keys("1234")
        .unwrap()
        .old_key;
    use base64::Engine as _;
    let raw_old_key_b64 =
        base64::engine::general_purpose::STANDARD.encode(old_key.expose_for_vault_storage());
    assert!(!journal_text.contains(&raw_old_key_b64));
}

#[test]
fn change_and_remove_resolve_or_refuse_a_pending_journal() {
    let (_dir, book, ids) = book_with_locked_notes();
    rotation_interrupted_before(&book, 1);
    let stale_key = super::verify_pin(&book.root, "5678").unwrap();
    assert!(remove_book_pin(&book, &stale_key).is_err());
    assert!(has_interrupted_rotation(&book));

    // A PIN change resumes the interrupted one first (the book is then on 5678).
    change_book_pin(&book, "5678", "9999", None).unwrap();
    assert!(!has_interrupted_rotation(&book));
    assert_every_note_opens_under(&book, &ids, "9999");
}

#[test]
fn rollback_continues_past_a_failed_restore_and_keeps_the_journal() {
    let (_dir, book, _ids) = book_with_locked_notes();

    // Rotation order is not creation order, so record which notes were converted first.
    let observed_ids = std::sync::Mutex::new(Vec::<NoteId>::new());
    let error = rotate_book_pin_observing_each_reencrypt(
        &book,
        "1234",
        "5678",
        None,
        &decrypt_note_with_recovery,
        &|note| {
            let mut observed = observed_ids.lock().unwrap();
            observed.push(note.id.clone());
            if observed.len() == 3 {
                // Sabotage the first (already converted) note's path so restoring it fails.
                let first_note_path = find_note_file(&book, &observed[0]);
                std::fs::remove_file(&first_note_path).unwrap();
                std::fs::create_dir_all(first_note_path.join("blocker")).unwrap();
                return Err(CoreError::PinLock("injected failure".to_string()));
            }
            Ok(())
        },
    )
    .expect_err("the injected failure must abort the rotation");
    let observed = observed_ids.into_inner().unwrap();
    let message = error.to_string();
    assert!(message.contains(observed[0].as_str()), "{message}");
    assert!(!message.contains(observed[1].as_str()), "{message}");
    assert!(has_interrupted_rotation(&book));

    // The second note was still restored under the old key despite the first one failing.
    let old_key = super::verify_pin(&book.root, "1234").unwrap();
    let second = book.store.read_note(&observed[1]).unwrap();
    assert_eq!(second.encryption.as_ref().unwrap().key_id, old_key.key_id());
}

fn find_note_file(book: &Book, id: &NoteId) -> std::path::PathBuf {
    let file_name = layout::note_filename(id);
    walkdir_find(&book.root, &file_name).expect("note file exists")
}

fn walkdir_find(dir: &std::path::Path, file_name: &str) -> Option<std::path::PathBuf> {
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = walkdir_find(&path, file_name) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|name| name == file_name) {
            return Some(path);
        }
    }
    None
}
