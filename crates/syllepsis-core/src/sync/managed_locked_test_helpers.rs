//! Shared fixtures for the locked-note managed-sync tests: two devices sharing one book id, a
//! book PIN, and locked-note edits made the way the app makes them.

use super::*;
use crate::model::ObjectType;
use crate::pinlock::BookKey;

pub(super) const TEST_PIN: &str = "correct horse battery";

/// Two books sharing one `book_id` ("devices"), with a PIN set on `a`.
pub(super) struct TwoDevices {
    pub(super) a: Book,
    pub(super) b: Book,
    pub(super) key: BookKey,
}

pub(super) fn two_devices(root: &Path) -> TwoDevices {
    let a = book_at(root.join("a"));
    let mut b = book_at(root.join("b"));
    b.metadata.book_id = a.metadata.book_id.clone();
    b.save_metadata().unwrap();
    let key = crate::app::pinlock::set_book_pin(&a, TEST_PIN, None).unwrap();
    TwoDevices { a, b, key }
}

pub(super) fn sync(book: &Book, remote: MemoryManagedObjectStore) -> MemoryManagedObjectStore {
    ManagedCloudSyncEngine::new(book, remote, "memory")
        .into_store_after_sync()
        .unwrap()
}

pub(super) fn sync_reporting(
    book: &Book,
    remote: MemoryManagedObjectStore,
) -> (ManagedCloudReport, MemoryManagedObjectStore) {
    let mut engine = ManagedCloudSyncEngine::new(book, remote, "memory");
    let report = engine.sync().unwrap();
    (report, engine.into_store())
}

pub(super) fn new_plain_note(book: &Book, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = body.into();
    book.save_note(&note).unwrap();
    note
}

/// Lock through the app path (seals commentary, reseeds the sidecar as LWW over ciphertext).
pub(super) fn lock(book: &Book, note: &Note, key: &BookKey) {
    crate::app::pinlock::set_note_pin_locked(book, note.id.as_str(), true, key).unwrap();
}

/// Unlock through the app path (reseeds the sidecar as a fresh Loro document).
pub(super) fn unlock(book: &Book, note: &Note, key: &BookKey) {
    crate::app::pinlock::set_note_pin_locked(book, note.id.as_str(), false, key).unwrap();
}

/// Replace a locked note's body with `plaintext`, re-encrypted, stamped `updated_seconds` after
/// the epoch so conflict tests control which side is newer.
pub(super) fn edit_locked(
    book: &Book,
    note: &Note,
    key: &BookKey,
    plaintext: &str,
    updated_seconds: i64,
) {
    let stored = book.store.read_note(&note.id).unwrap();
    let mut plain = crate::pinlock::decrypt_note(&stored, key).unwrap();
    plain.body = plaintext.into();
    plain.metadata.dates.updated = chrono::DateTime::from_timestamp(updated_seconds, 0).unwrap();
    crate::pinlock::encrypt_note(&mut plain, key).unwrap();
    book.save_note(&plain).unwrap();
}

pub(super) fn edit_plain(book: &Book, note: &Note, body: &str) {
    let mut stored = book.store.read_note(&note.id).unwrap();
    stored.body = body.into();
    book.save_note(&stored).unwrap();
}

/// The decrypted body of the note as stored on `book`.
pub(super) fn plaintext_on(book: &Book, note: &Note, key: &BookKey) -> String {
    book.store.refresh().unwrap();
    let stored = book.store.read_note(&note.id).unwrap();
    if stored.is_pin_locked() {
        crate::pinlock::decrypt_note(&stored, key).unwrap().body
    } else {
        stored.body
    }
}

pub(super) fn stored_bytes(book: &Book, note: &Note) -> Vec<u8> {
    book.store.refresh().unwrap();
    let path = book
        .store
        .indexed_note_file_path(&note.id)
        .unwrap()
        .unwrap();
    std::fs::read(path).unwrap()
}

/// Every cloud object's bytes, joined, for "this text never reached the cloud" checks.
pub(super) fn cloud_contains(remote: &MemoryManagedObjectStore, needle: &str) -> bool {
    remote
        .objects()
        .values()
        .any(|bytes| String::from_utf8_lossy(bytes).contains(needle))
}

/// Contents of every file in this device's sync trash.
pub(super) fn sync_trash_contents(book: &Book) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(crate::sync::sync_trash_dir(&book.root)) else {
        return Vec::new();
    };
    entries
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect()
}
