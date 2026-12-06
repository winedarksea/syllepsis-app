//! A failed unlock must not leave a still-locked note's commentary (or its sidecars) in plaintext:
//! everything written before the failure is sealed again, and the unlock stays retryable.

use super::tests_commentary::{
    assert_commentary_restored, assert_no_plaintext_copies, book_with_commented_note,
};
use super::*;
use std::os::unix::fs::PermissionsExt;

/// Make the book root read-only, so `save_note` (an atomic write into the root) fails while the
/// `_commentary/` and `_crdt/` subdirectories stay writable. Restored on drop.
struct ReadOnlyBookRoot<'a> {
    root: &'a std::path::Path,
}

impl<'a> ReadOnlyBookRoot<'a> {
    fn new(root: &'a std::path::Path) -> Self {
        std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o555)).unwrap();
        ReadOnlyBookRoot { root }
    }
}

impl Drop for ReadOnlyBookRoot<'_> {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(self.root, std::fs::Permissions::from_mode(0o755));
    }
}

#[test]
fn an_unlock_whose_note_save_fails_reseals_the_commentary_it_already_wrote() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;
    set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();

    let failed_unlock = {
        let _read_only = ReadOnlyBookRoot::new(&book.root);
        set_note_pin_locked(book, fixture.note_id.as_str(), false, &fixture.key)
    };

    assert!(failed_unlock.is_err());
    assert!(book
        .store
        .read_note(&fixture.note_id)
        .unwrap()
        .is_pin_locked());
    for child in book.read_all_commentary_notes().unwrap() {
        assert!(
            child.is_pin_locked(),
            "commentary {} was left unsealed by the failed unlock",
            child.id
        );
    }
    assert_no_plaintext_copies(book);

    let retried = set_note_pin_locked(book, fixture.note_id.as_str(), false, &fixture.key)
        .expect("a failed unlock must stay retryable");
    assert_eq!(retried.commentary_objects_transitioned, 2);
    assert_commentary_restored(book, &fixture.note_id);
}

#[test]
fn an_unlock_whose_note_sidecar_reseed_fails_leaves_the_note_locked_and_sealed() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;
    set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();
    let sidecar_path = crate::storage::layout::crdt_sidecar_path(&book.root, &fixture.note_id);
    let locked_sidecar = std::fs::read(&sidecar_path).unwrap();
    std::fs::remove_file(&sidecar_path).unwrap();
    std::fs::create_dir_all(sidecar_path.join("blocker")).unwrap();

    assert!(set_note_pin_locked(book, fixture.note_id.as_str(), false, &fixture.key).is_err());
    assert!(book
        .store
        .read_note(&fixture.note_id)
        .unwrap()
        .is_pin_locked());
    for child in book.read_all_commentary_notes().unwrap() {
        assert!(child.is_pin_locked());
    }

    std::fs::remove_dir_all(&sidecar_path).unwrap();
    std::fs::write(&sidecar_path, locked_sidecar).unwrap();
    assert_no_plaintext_copies(book);
    set_note_pin_locked(book, fixture.note_id.as_str(), false, &fixture.key)
        .expect("retry must complete the unlock");
    assert_commentary_restored(book, &fixture.note_id);
}
