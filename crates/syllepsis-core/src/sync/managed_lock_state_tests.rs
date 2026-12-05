//! PIN-locked notes stay out of the Loro patch log; the local state cache is written atomically
//! and an unreadable cache is rebuilt instead of blocking sync.

use super::safety::note_synced_to_second_device;
use super::*;
use crate::model::ObjectType;

fn test_book_key() -> crate::pinlock::BookKey {
    crate::pinlock::BookKey::new([7u8; 32], "test0001".to_string())
}

fn patch_count(remote: &MemoryManagedObjectStore, book: &Book, note: &Note) -> usize {
    let prefix = format!(
        "syllepsis-sync/books/{}/notes/{}/patches/",
        book.metadata.book_id,
        note.id.ulid()
    );
    remote
        .list(&prefix, ManagedObjectListDepth::ImmediateChildren)
        .unwrap()
        .len()
}

#[test]
fn locking_a_synced_note_uploads_no_ciphertext_patch() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, _b, remote, note) = note_synced_to_second_device(tmp.path());
    let patches_before_lock = patch_count(&remote, &a, &note);

    let mut locked = a.store.read_note(&note.id).unwrap();
    crate::pinlock::encrypt_note(&mut locked, &test_book_key()).unwrap();
    a.save_note(&locked).unwrap();
    let mut engine = ManagedCloudSyncEngine::new(&a, remote, "memory");
    let report = engine.sync().unwrap();
    let remote = engine.into_store();

    assert_eq!(patch_count(&remote, &a, &note), patches_before_lock);
    assert_eq!(
        report.skipped_pin_locked_notes,
        vec![note.id.as_str().to_string()]
    );
    assert_eq!(
        a.store.read_note(&note.id).unwrap().body,
        locked.body,
        "the local ciphertext must be left exactly as saved"
    );
}

#[test]
fn locked_remote_only_note_is_not_reconstructed_from_loro() {
    let tmp = tempfile::tempdir().unwrap();
    let a = book_at(tmp.path().join("a"));
    let mut fresh_device = book_at(tmp.path().join("fresh"));
    fresh_device.metadata.book_id = a.metadata.book_id.clone();
    fresh_device.save_metadata().unwrap();
    let mut note = a.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    crate::pinlock::encrypt_note(&mut note, &test_book_key()).unwrap();
    a.save_note(&note).unwrap();

    let remote = ManagedCloudSyncEngine::new(&a, MemoryManagedObjectStore::default(), "memory")
        .into_store_after_sync()
        .unwrap();
    assert_eq!(patch_count(&remote, &a, &note), 0);
    let mut engine = ManagedCloudSyncEngine::new(&fresh_device, remote, "memory");
    let report = engine.sync().unwrap();

    assert!(report.reconstructed_notes.is_empty());
    assert_eq!(
        report.skipped_pin_locked_notes,
        vec![note.id.as_str().to_string()]
    );
    assert!(fresh_device
        .store
        .read_note_if_exists(&note.id)
        .unwrap()
        .is_none());
}

#[test]
fn unparseable_state_file_is_treated_as_absent_and_rewritten() {
    let tmp = tempfile::tempdir().unwrap();
    let book = book_at(tmp.path().join("a"));
    let mut note = book.new_note(ObjectType::Note, "n").unwrap();
    note.body = "body".into();
    book.save_note(&note).unwrap();
    let state_file = state::state_path(&book.root, "memory");
    std::fs::create_dir_all(state_file.parent().unwrap()).unwrap();
    std::fs::write(&state_file, b"{\"provider\": \"mem").unwrap();

    ManagedCloudSyncEngine::new(&book, MemoryManagedObjectStore::default(), "memory")
        .sync()
        .unwrap();

    let reloaded = ManagedCloudSyncState::load(&book.root, "memory").unwrap();
    assert_eq!(reloaded.provider, "memory");
    assert!(reloaded
        .exported_version_vectors
        .contains_key(note.id.ulid()));
}

/// After compaction the snapshot is the only base for a note; an absent state cache must not
/// make the manifest forget it, or a new device would rebuild the note from nothing.
#[test]
fn absent_state_after_compaction_keeps_the_snapshot_in_the_manifest() {
    let tmp = tempfile::tempdir().unwrap();
    let a = book_at(tmp.path().join("a"));
    let mut fresh_device = book_at(tmp.path().join("fresh"));
    fresh_device.metadata.book_id = a.metadata.book_id.clone();
    fresh_device.save_metadata().unwrap();
    let mut note = a.new_note(ObjectType::Note, "n").unwrap();
    note.body = "compacted body".into();
    a.save_note(&note).unwrap();
    let remote = ManagedCloudSyncEngine::new(&a, MemoryManagedObjectStore::default(), "memory")
        .into_store_after_sync()
        .unwrap();
    let mut engine = ManagedCloudSyncEngine::new(&a, remote, "memory");
    engine.compact().unwrap();
    let remote = engine.into_store();

    std::fs::remove_file(state::state_path(&a.root, "memory")).unwrap();
    let mut engine = ManagedCloudSyncEngine::new(&a, remote, "memory");
    engine.sync().unwrap();
    let manifest = engine.load_manifest().unwrap().unwrap();
    let record = manifest
        .notes
        .iter()
        .find(|record| record.note.id == note.id)
        .unwrap();
    assert!(record.latest_snapshot_path.is_some());
    ManagedCloudSyncEngine::new(&fresh_device, engine.into_store(), "memory")
        .into_store_after_sync()
        .unwrap();

    assert_eq!(
        fresh_device.store.read_note(&note.id).unwrap().body,
        "compacted body"
    );
}
