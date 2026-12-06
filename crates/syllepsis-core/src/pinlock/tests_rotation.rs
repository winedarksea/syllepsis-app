use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::app::pinlock::{
    change_book_pin, decrypt_note_with_recovery, pin_hint, set_book_pin, set_note_pin_locked,
    unlock_book,
};
use crate::id::NoteId;
use crate::model::ObjectType;
use crate::storage::NoteStore;

/// A book with `bodies.len()` locked notes, plus the ids in creation order.
fn book_with_locked_notes(bodies: &[&str]) -> (tempfile::TempDir, Book, Vec<NoteId>) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", Some("old hint".to_string())).unwrap();
    let mut ids = Vec::new();
    for (index, body) in bodies.iter().enumerate() {
        let mut note = book
            .new_note(ObjectType::Note, format!("note {index}"))
            .unwrap();
        note.summary = format!("summary {index}");
        note.body = (*body).to_string();
        book.save_note(&note).unwrap();
        set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
        ids.push(note.id);
    }
    (dir, book, ids)
}

/// Every markdown note plus the keycheck, by path, for byte-identity assertions.
fn snapshot_notes_and_keycheck(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut snapshot = BTreeMap::new();
    collect_note_and_keycheck_bytes(root, &mut snapshot);
    snapshot
}

fn collect_note_and_keycheck_bytes(dir: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_note_and_keycheck_bytes(&path, into);
            continue;
        }
        let is_note = path.extension().is_some_and(|ext| ext == "md");
        let is_keycheck = path.file_name().is_some_and(|name| name == "_pinlock.json");
        if is_note || is_keycheck {
            into.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
}

#[test]
fn rotation_rolls_the_whole_book_back_to_the_old_pin_when_a_note_fails_midway() {
    let bodies = ["secret zero", "secret one", "secret two"];
    let (_d, book, ids) = book_with_locked_notes(&bodies);
    let old_key = unlock_book(&book, "1234").unwrap();

    // Fail on the second note, so the first is already converted and must be rolled back.
    let attempts = AtomicUsize::new(0);
    let error = rotate_book_pin_observing_each_reencrypt(
        &book,
        "1234",
        "5678",
        Some("new hint".to_string()),
        &decrypt_note_with_recovery,
        &|_note| {
            if attempts.fetch_add(1, Ordering::SeqCst) == 1 {
                Err(CoreError::PinLock(
                    "injected re-encrypt failure".to_string(),
                ))
            } else {
                Ok(())
            }
        },
    )
    .expect_err("injected failure must abort the rotation");
    assert!(error.to_string().contains("rolled back"), "{error}");

    // The old PIN still opens the book, and the new one was never adopted.
    let reverified = unlock_book(&book, "1234").unwrap();
    assert_eq!(reverified.key_id(), old_key.key_id());
    assert!(unlock_book(&book, "5678").is_err());
    assert_eq!(pin_hint(&book).unwrap().as_deref(), Some("old hint"));

    // Every note — including the one already converted before the failure — reads under it.
    for (id, expected_body) in ids.iter().zip(bodies) {
        let stored = book.store.read_note(id).unwrap();
        assert!(stored.is_pin_locked());
        assert_eq!(stored.encryption.as_ref().unwrap().key_id, old_key.key_id());
        let plain = super::super::decrypt_note(&stored, &reverified).unwrap();
        assert_eq!(plain.body, expected_body);
    }
}

#[test]
fn preflight_failure_leaves_the_keycheck_and_every_note_byte_identical() {
    let (_d, book, ids) = book_with_locked_notes(&["readable secret", "unreadable secret"]);

    // Corrupt the second note's *summary* ciphertext: plaintext-artifact recovery can only
    // rebuild a body, so this is genuinely undecryptable and must abort the pre-flight.
    let mut broken = book.store.read_note(&ids[1]).unwrap();
    broken.summary.push('A');
    book.save_note(&broken).unwrap();

    let before = snapshot_notes_and_keycheck(&book.root);
    assert!(before.len() >= 3, "expected 2 notes + keycheck: {before:?}");

    let error = change_book_pin(&book, "1234", "5678", Some("new hint".to_string()))
        .expect_err("an undecryptable locked note must abort the PIN change");
    assert!(
        error.to_string().contains("could not be decrypted"),
        "{error}"
    );

    assert_eq!(snapshot_notes_and_keycheck(&book.root), before);
    assert!(unlock_book(&book, "1234").is_ok());
    assert!(unlock_book(&book, "5678").is_err());
}

#[test]
fn rotation_never_leaves_the_book_without_a_keycheck() {
    let (_d, book, _ids) = book_with_locked_notes(&["secret"]);
    let keycheck_path = layout::pinlock_path(&book.root);

    // The observer runs between the new keycheck landing and the first note rewrite — the exact
    // window the old remove-then-create sequence left empty.
    rotate_book_pin_observing_each_reencrypt(
        &book,
        "1234",
        "5678",
        None,
        &decrypt_note_with_recovery,
        &|_note| {
            assert!(keycheck_path.is_file(), "keycheck vanished mid-rotation");
            Ok(())
        },
    )
    .unwrap();
    assert!(keycheck_path.is_file());
}
