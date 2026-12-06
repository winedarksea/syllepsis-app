//! Rotation and PIN removal must refuse while any note file fails to load: a locked note that is
//! skipped because it does not parse would keep ciphertext under a key that no longer exists.

use crate::app::pinlock::{
    change_book_pin, remove_book_pin, set_book_pin, set_note_pin_locked, unlock_book,
};
use crate::model::ObjectType;
use crate::storage::{layout, Book};

/// A book with one healthy locked note and one note file whose frontmatter cannot be parsed.
fn book_with_locked_note_and_unparseable_file() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    book.save_note(&note).unwrap();
    set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
    // Stands in for a locked note whose file a sync conflict or external editor broke.
    std::fs::write(
        book.root.join("broken-locked-note.md"),
        "---\nid: [this is not valid\n---\nciphertext\n",
    )
    .unwrap();
    (dir, book)
}

#[test]
fn change_book_pin_refuses_while_a_note_file_fails_to_load() {
    let (_dir, book) = book_with_locked_note_and_unparseable_file();
    let keycheck_before = std::fs::read(layout::pinlock_path(&book.root)).unwrap();

    let error = change_book_pin(&book, "1234", "5678", None)
        .expect_err("rotation must refuse while a note cannot be loaded");
    assert!(error.to_string().contains("broken-locked-note"), "{error}");

    assert_eq!(
        std::fs::read(layout::pinlock_path(&book.root)).unwrap(),
        keycheck_before
    );
    assert!(unlock_book(&book, "1234").is_ok());
}

#[test]
fn change_book_pin_refuses_while_a_commentary_file_fails_to_load() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    set_book_pin(&book, "1234", None).unwrap();
    let commentary_dir = layout::commentary_dir(&book.root);
    std::fs::create_dir_all(&commentary_dir).unwrap();
    // Stands in for sealed commentary a sync conflict broke: it would keep the old key forever.
    std::fs::write(
        commentary_dir.join("broken-sealed-commentary.md"),
        "---\nid: [this is not valid\n---\nciphertext\n",
    )
    .unwrap();

    let error = change_book_pin(&book, "1234", "5678", None)
        .expect_err("rotation must refuse while a commentary file cannot be loaded");
    assert!(
        error.to_string().contains("broken-sealed-commentary"),
        "{error}"
    );
    assert!(unlock_book(&book, "1234").is_ok());
}

#[test]
fn remove_book_pin_refuses_while_a_note_file_fails_to_load() {
    let (_dir, book) = book_with_locked_note_and_unparseable_file();
    let key = unlock_book(&book, "1234").unwrap();

    let error = remove_book_pin(&book, &key)
        .expect_err("PIN removal must refuse while a note cannot be loaded");
    assert!(error.to_string().contains("broken-locked-note"), "{error}");
    assert!(layout::pinlock_path(&book.root).is_file());
}

#[test]
fn book_wide_pin_operations_are_not_blocked_by_an_unreadable_world_file() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let worlds_dir = layout::worlds_dir(&book.root);
    std::fs::create_dir_all(&worlds_dir).unwrap();
    // Worlds hold no notes or keys, so this file cannot strand a locked note.
    std::fs::write(
        worlds_dir.join("broken.md"),
        "---\nid: [this is not valid\n---\n",
    )
    .unwrap();

    set_book_pin(&book, "1234", None).unwrap();
    change_book_pin(&book, "1234", "5678", None).unwrap();
    let key = unlock_book(&book, "5678").unwrap();
    remove_book_pin(&book, &key).unwrap();
}
