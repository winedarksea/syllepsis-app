//! PIN-locked notes leave the Loro patch log and travel as whole stored files; the local state
//! cache is written atomically and an unreadable cache is rebuilt instead of blocking sync.

use super::locked_helpers::*;
use super::*;

pub(super) fn patch_count(remote: &MemoryManagedObjectStore, book: &Book, note: &Note) -> usize {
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
fn locking_a_synced_note_uploads_its_stored_file_and_no_patch() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "before the lock");
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let patches_before_lock = patch_count(&remote, &devices.a, &note);

    lock(&devices.a, &note, &devices.key);
    edit_locked(&devices.a, &note, &devices.key, "LOCKED-SENTINEL", 1_000);
    let (report, remote) = sync_reporting(&devices.a, remote);

    assert_eq!(patch_count(&remote, &devices.a, &note), patches_before_lock);
    assert_eq!(report.uploaded_whole_note_revisions.len(), 1);
    let uploaded = remote
        .get(&report.uploaded_whole_note_revisions[0])
        .unwrap();
    assert_eq!(
        uploaded,
        stored_bytes(&devices.a, &note),
        "the revision is the stored file, byte for byte"
    );
    assert!(!cloud_contains(&remote, "LOCKED-SENTINEL"));
}

#[test]
fn locked_remote_only_note_is_downloaded_whole_on_a_new_device() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "draft");
    lock(&devices.a, &note, &devices.key);
    edit_locked(
        &devices.a,
        &note,
        &devices.key,
        "written while locked",
        1_000,
    );

    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    assert_eq!(patch_count(&remote, &devices.a, &note), 0);
    let (report, remote) = sync_reporting(&devices.b, remote);

    assert!(report.reconstructed_notes.is_empty());
    assert_eq!(report.downloaded_whole_note_revisions.len(), 1);
    assert!(report.pinlock_keycheck_transferred);
    assert_eq!(
        stored_bytes(&devices.b, &note),
        stored_bytes(&devices.a, &note)
    );
    // The new device opens it with the book PIN, through the keycheck that came with it.
    let key_on_b = crate::pinlock::keycheck::verify_pin(&devices.b.root, TEST_PIN).unwrap();
    assert_eq!(
        plaintext_on(&devices.b, &note, &key_on_b),
        "written while locked"
    );
    let manifest = ManagedCloudSyncEngine::new(&devices.b, remote, "memory")
        .load_manifest()
        .unwrap()
        .unwrap();
    let record = manifest
        .notes
        .iter()
        .find(|record| record.note.id == note.id)
        .unwrap();
    assert!(record.note.body.is_empty());
    assert_eq!(
        record.whole_note_revision_path.as_deref(),
        Some(report.downloaded_whole_note_revisions[0].as_str())
    );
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
