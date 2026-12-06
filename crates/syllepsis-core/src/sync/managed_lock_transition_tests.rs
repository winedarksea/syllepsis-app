//! A note locked or unlocked on one device while another still has the other state. Rule: the
//! locked side wins a lock-state mismatch and the plaintext loser goes to the losing device's sync
//! trash; an unlock made on top of the last synced locked revision propagates as a plaintext
//! revision, after which the Loro log takes over again without duplicating text.

use super::lock_state::patch_count;
use super::locked_helpers::*;
use super::*;

#[test]
fn lock_on_a_while_b_edits_plaintext_keeps_b_edit_in_b_sync_trash() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "shared base");
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let remote = sync(&devices.b, remote);

    lock(&devices.a, &note, &devices.key);
    edit_plain(&devices.b, &note, "shared base + B-PLAINTEXT-EDIT");
    let remote = sync(&devices.a, remote);
    let (b_report, remote) = sync_reporting(&devices.b, remote);

    assert_eq!(b_report.plaintext_moved_to_sync_trash.len(), 1);
    assert!(sync_trash_contents(&devices.b)
        .iter()
        .any(|text| text.contains("B-PLAINTEXT-EDIT")));
    assert_eq!(
        stored_bytes(&devices.b, &note),
        stored_bytes(&devices.a, &note)
    );
    assert_eq!(plaintext_on(&devices.b, &note, &devices.key), "shared base");

    sync(&devices.a, remote);
    assert_eq!(plaintext_on(&devices.a, &note, &devices.key), "shared base");
    assert!(devices.a.store.read_note(&note.id).unwrap().is_pin_locked());
}

#[test]
fn lock_on_b_while_a_edits_plaintext_also_resolves_to_the_locked_side() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "base");
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let remote = sync(&devices.b, remote);

    edit_plain(&devices.a, &note, "base + A-EDIT");
    lock(&devices.b, &note, &devices.key);
    let remote = sync(&devices.a, remote);
    let remote = sync(&devices.b, remote);
    let (a_report, _) = sync_reporting(&devices.a, remote);

    assert!(devices.a.store.read_note(&note.id).unwrap().is_pin_locked());
    assert_eq!(
        stored_bytes(&devices.a, &note),
        stored_bytes(&devices.b, &note)
    );
    // B locked before importing A's patch, so the locked text lacks A's edit; A keeps it in trash.
    assert_eq!(plaintext_on(&devices.b, &note, &devices.key), "base");
    assert_eq!(a_report.plaintext_moved_to_sync_trash.len(), 1);
    assert!(sync_trash_contents(&devices.a)
        .iter()
        .any(|text| text.contains("A-EDIT")));
}

#[test]
fn unlock_propagates_and_loro_resumes_without_duplicated_text() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "alpha");
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let remote = sync(&devices.b, remote);
    lock(&devices.a, &note, &devices.key);
    let remote = sync(&devices.a, remote);
    let remote = sync(&devices.b, remote);
    assert!(devices.b.store.read_note(&note.id).unwrap().is_pin_locked());
    // An edit while locked makes the unlock's freshly reseeded sidecar differ from the cloud
    // history under the same peer and op counters: it must not be trusted.
    edit_locked(&devices.a, &note, &devices.key, "omega", 2_000);
    let remote = sync(&devices.a, remote);
    let remote = sync(&devices.b, remote);

    unlock(&devices.a, &note, &devices.key);
    edit_plain(&devices.a, &note, "omega beta");
    let remote = sync(&devices.a, remote);
    assert_eq!(
        loro_log_text_seen_by_a_fresh_device(&devices, &note, &remote, "fresh-after-unlock"),
        "omega beta"
    );
    let (b_report, remote) = sync_reporting(&devices.b, remote);
    assert_eq!(b_report.downloaded_whole_note_revisions.len(), 1);
    assert!(!devices.b.store.read_note(&note.id).unwrap().is_pin_locked());
    assert_eq!(plaintext_on(&devices.b, &note, &devices.key), "omega beta");

    edit_plain(&devices.b, &note, "omega beta gamma");
    let remote = sync(&devices.b, remote);
    let remote = sync(&devices.a, remote);
    let remote = sync(&devices.b, remote);
    let remote = sync(&devices.a, remote);

    assert_eq!(
        plaintext_on(&devices.a, &note, &devices.key),
        "omega beta gamma"
    );
    assert_eq!(
        plaintext_on(&devices.b, &note, &devices.key),
        "omega beta gamma"
    );
    assert_eq!(
        loro_log_text_seen_by_a_fresh_device(&devices, &note, &remote, "fresh-at-end"),
        "omega beta gamma"
    );
}

/// The note as a new device rebuilds it from the Loro log alone (a plaintext head is not taken
/// whole), so this checks the cloud history itself, not just the two devices' files.
fn loro_log_text_seen_by_a_fresh_device(
    devices: &TwoDevices,
    note: &Note,
    remote: &MemoryManagedObjectStore,
    name: &str,
) -> String {
    let mut fresh = book_at(devices.a.root.parent().unwrap().join(name));
    fresh.metadata.book_id = devices.a.metadata.book_id.clone();
    fresh.save_metadata().unwrap();
    sync(&fresh, remote.clone());
    fresh.store.refresh().unwrap();
    fresh.store.read_note(&note.id).unwrap().body
}

#[test]
fn unlock_on_a_new_device_that_only_ever_saw_the_locked_note() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "one");
    lock(&devices.a, &note, &devices.key);
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let remote = sync(&devices.b, remote);

    unlock(&devices.b, &note, &devices.key);
    edit_plain(&devices.b, &note, "one two");
    let remote = sync(&devices.b, remote);
    let remote = sync(&devices.a, remote);
    edit_plain(&devices.a, &note, "one two three");
    let remote = sync(&devices.a, remote);
    sync(&devices.b, remote);

    assert_eq!(
        plaintext_on(&devices.a, &note, &devices.key),
        "one two three"
    );
    assert_eq!(
        plaintext_on(&devices.b, &note, &devices.key),
        "one two three"
    );
}

#[test]
fn compaction_does_not_snapshot_a_locked_note_sidecar() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let note = new_plain_note(&devices.a, "pre-lock");
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    lock(&devices.a, &note, &devices.key);
    let remote = sync(&devices.a, remote);
    let patches_before = patch_count(&remote, &devices.a, &note);

    let mut engine = ManagedCloudSyncEngine::new(&devices.a, remote, "memory");
    let report = engine.compact().unwrap();
    let remote = engine.into_store();

    assert!(report.uploaded_snapshots.is_empty());
    let snapshot_prefix = format!(
        "syllepsis-sync/books/{}/notes/{}/snapshots/",
        devices.a.metadata.book_id,
        note.id.ulid()
    );
    assert!(remote
        .list(&snapshot_prefix, ManagedObjectListDepth::ImmediateChildren)
        .unwrap()
        .is_empty());
    // Pre-lock plaintext patches are kept: they are the history an unlock rebuilds from.
    assert_eq!(patch_count(&remote, &devices.a, &note), patches_before);
}
