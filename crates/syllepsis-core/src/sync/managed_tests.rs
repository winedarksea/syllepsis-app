use super::*;
#[cfg(feature = "loro")]
use crate::model::ObjectType;
#[cfg(feature = "loro")]
use std::path::Path;
use std::path::PathBuf;

#[cfg(feature = "loro")]
#[path = "managed_lock_state_tests.rs"]
mod lock_state;
#[cfg(feature = "loro")]
#[path = "managed_lock_transition_tests.rs"]
mod lock_transition;
#[cfg(feature = "loro")]
#[path = "managed_locked_exchange_tests.rs"]
mod locked_exchange;
#[cfg(feature = "loro")]
#[path = "managed_locked_test_helpers.rs"]
mod locked_helpers;
#[cfg(feature = "loro")]
#[path = "managed_locked_review_tests.rs"]
mod locked_review;
#[cfg(feature = "loro")]
#[path = "managed_manifest_cache_tests.rs"]
mod manifest_cache;
#[cfg(feature = "loro")]
#[path = "managed_safety_tests.rs"]
mod safety;

fn book_at(path: PathBuf) -> Book {
    Book::create(path, "Shared").unwrap()
}

#[cfg(feature = "loro")]
#[test]
fn two_devices_upload_concurrent_patches_and_converge() {
    let tmp = tempfile::tempdir().unwrap();
    let a = book_at(tmp.path().join("a"));
    let mut b = book_at(tmp.path().join("b"));
    b.metadata.book_id = a.metadata.book_id.clone();
    b.save_metadata().unwrap();
    let mut remote = MemoryManagedObjectStore::default();

    let mut note = a.new_note(ObjectType::Note, "shared").unwrap();
    note.body = "base.".into();
    a.save_note(&note).unwrap();
    remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    // B reconstructs from A's patch, getting A's Loro history (no spurious local op).
    remote = ManagedCloudSyncEngine::new(&b, remote, "memory")
        .into_store_after_sync()
        .unwrap();

    let mut note_a = a.store.read_note(&note.id).unwrap();
    note_a.body = "base. from-a".into();
    a.save_note(&note_a).unwrap();
    let mut note_b = b.store.read_note(&note.id).unwrap();
    note_b.body = "from-b base.".into();
    b.save_note(&note_b).unwrap();

    remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    remote = ManagedCloudSyncEngine::new(&b, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    let _ = remote;

    a.store.refresh().unwrap();
    b.store.refresh().unwrap();
    let final_a = a.store.read_note(&note.id).unwrap().body;
    let final_b = b.store.read_note(&note.id).unwrap().body;
    assert_eq!(final_a, final_b, "both devices must converge to same text");
    assert!(
        final_a.contains("from-a"),
        "A's edit must survive: {final_a:?}"
    );
    assert!(
        final_a.contains("from-b"),
        "B's edit must survive: {final_a:?}"
    );
}

#[cfg(feature = "loro")]
#[test]
fn duplicate_patch_download_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let a = book_at(tmp.path().join("a"));
    let mut b = book_at(tmp.path().join("b"));
    b.metadata.book_id = a.metadata.book_id.clone();
    b.save_metadata().unwrap();
    let mut remote = MemoryManagedObjectStore::default();
    let mut note = a.new_note(ObjectType::Note, "n").unwrap();
    note.body = "one".into();
    a.save_note(&note).unwrap();

    remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();
    let mut engine = ManagedCloudSyncEngine::new(&b, remote, "memory");
    let first = engine.sync().unwrap();
    let second = engine.sync().unwrap();
    // First sync reconstructs the note (downloaded via manifest), second is a no-op.
    assert!(
        !first.reconstructed_notes.is_empty() || !first.downloaded_patches.is_empty(),
        "first sync must bring in the remote note"
    );
    assert!(
        second.downloaded_patches.is_empty(),
        "second sync must not re-download"
    );
    assert_eq!(
        second.skipped_notes, 1,
        "second sync must skip the up-to-date note"
    );
}

#[cfg(feature = "loro")]
#[test]
fn compact_removes_patches_and_upload_after_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let a = book_at(tmp.path().join("a"));
    let mut remote = MemoryManagedObjectStore::default();
    let mut note = a.new_note(ObjectType::Note, "n").unwrap();
    note.body = "compactable".into();
    a.save_note(&note).unwrap();
    remote = ManagedCloudSyncEngine::new(&a, remote, "memory")
        .into_store_after_sync()
        .unwrap();

    let patch_prefix = format!(
        "syllepsis-sync/books/{}/notes/{}/patches/",
        a.metadata.book_id,
        note.id.ulid()
    );
    let patches_before = remote
        .list(&patch_prefix, ManagedObjectListDepth::ImmediateChildren)
        .unwrap()
        .len();
    assert!(patches_before > 0, "must have patches before compaction");

    let mut engine = ManagedCloudSyncEngine::new(&a, remote, "memory");
    let report = engine.compact().unwrap();
    assert!(!report.uploaded_snapshots.is_empty());
    let remote = engine.into_store();

    let patches_after = remote
        .list(&patch_prefix, ManagedObjectListDepth::ImmediateChildren)
        .unwrap()
        .len();
    assert_eq!(patches_after, 0, "compact must delete superseded patches");
}

#[test]
fn managed_sync_refuses_lww() {
    let tmp = tempfile::tempdir().unwrap();
    let mut book = book_at(tmp.path().join("a"));
    book.config.sync.crdt_backend = crate::crdt::LWW_BACKEND.to_string();
    let mut engine = ManagedCloudSyncEngine::new(&book, MemoryManagedObjectStore::default(), "m");
    let err = engine.sync().unwrap_err();
    assert!(err.to_string().contains("requires Loro"));
}

impl<'a> ManagedCloudSyncEngine<'a, MemoryManagedObjectStore> {
    #[cfg(feature = "loro")]
    pub(super) fn into_store_after_sync(mut self) -> CoreResult<MemoryManagedObjectStore> {
        self.sync()?;
        Ok(self.into_store())
    }
}
