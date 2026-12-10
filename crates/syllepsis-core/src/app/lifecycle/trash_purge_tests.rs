//! A deletion delay that fails validation (a hand-edited 0, or one past the accepted range) must
//! never purge the Trash or the sync trash, and must never panic the startup purge.

use super::*;
use crate::app::commands::create_note;
use crate::app::lifecycle::{policy_overview, request_deletion};
use crate::model::ObjectType;
use crate::storage::layout;

fn book_with_hand_edited_deletion_delay(days_text: &str) -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let config_path = book.root.join(layout::CONFIG_FILE);
    let config = std::fs::read_to_string(&config_path).unwrap();
    assert!(config.contains("deletion_delay_days: 30"), "{config}");
    std::fs::write(
        &config_path,
        config.replace(
            "deletion_delay_days: 30",
            &format!("deletion_delay_days: {days_text}"),
        ),
    )
    .unwrap();
    let reopened = Book::open(dir.path().join("book")).unwrap();
    (dir, reopened)
}

fn trash_a_note(book: &Book) -> String {
    let note = create_note(book, ObjectType::Note, "in the trash", None).unwrap();
    request_deletion(book, &note.id).unwrap();
    note.id
}

fn put_old_entry_in_sync_trash(book: &Book) -> std::path::PathBuf {
    let original = book.root.join("remotely-deleted.md");
    std::fs::write(&original, b"recoverable bytes").unwrap();
    crate::sync::move_to_sync_trash(
        &book.root,
        &original,
        "remotely-deleted.md",
        Utc::now() - Duration::days(400),
    )
    .unwrap()
}

#[test]
fn hand_edited_zero_deletion_delay_never_purges_the_trash() {
    let (_dir, book) = book_with_hand_edited_deletion_delay("0");
    assert_eq!(book.config.cleanup.deletion_delay_days, 0);
    let trashed = trash_a_note(&book);
    let sync_trash_entry = put_old_entry_in_sync_trash(&book);

    let outcome = purge_expired(&book, Utc::now() + Duration::days(1)).unwrap();

    assert!(outcome.purged.is_empty(), "{outcome:?}");
    let refusal = outcome
        .deletion_delay_rejected
        .expect("the invalid delay is reported");
    assert!(refusal.contains("cleanup.deletion_delay_days"), "{refusal}");
    assert!(book
        .store
        .read_note(&crate::id::NoteId::parse(&trashed).unwrap())
        .is_ok());
    assert!(sync_trash_entry.exists(), "the sync trash is kept too");
    let overview = policy_overview(&book).unwrap();
    assert_eq!(
        overview.pending_deletion[0].purge_at,
        DateTime::<Utc>::MAX_UTC
    );
}

#[test]
fn overflowing_deletion_delay_with_a_sync_trash_entry_never_panics() {
    let (_dir, book) = book_with_hand_edited_deletion_delay("100000000");
    let sync_trash_entry = put_old_entry_in_sync_trash(&book);

    let outcome = purge_expired_now(&book).unwrap();

    assert!(outcome.purged.is_empty());
    assert!(outcome.deletion_delay_rejected.is_some());
    assert!(sync_trash_entry.exists());
}

#[test]
fn valid_deletion_delay_reports_no_rejection_and_purges_the_sync_trash() {
    let (_dir, book) = book_with_hand_edited_deletion_delay("30");
    let sync_trash_entry = put_old_entry_in_sync_trash(&book);

    let outcome = purge_expired_now(&book).unwrap();

    assert_eq!(outcome.deletion_delay_rejected, None);
    assert!(!sync_trash_entry.exists());
}

#[test]
fn purging_a_trashed_table_note_removes_its_csv_companion() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let table = create_note(&book, ObjectType::Table, "data", None).unwrap();
    let table_id = crate::id::NoteId::parse(&table.id).unwrap();
    let csv_path = layout::table_companion_csv_path(&book.root, &table_id);
    assert!(csv_path.exists(), "a table note is created with its CSV");
    request_deletion(&book, &table.id).unwrap();

    let outcome = purge_expired(&book, Utc::now() + Duration::days(400)).unwrap();

    assert_eq!(outcome.purged, vec![table.id.clone()]);
    assert!(
        !csv_path.exists(),
        "the CSV companion is purged with its note"
    );
}
