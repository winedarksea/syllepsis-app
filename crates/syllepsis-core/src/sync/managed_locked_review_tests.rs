//! Review regressions: a stale unlock revision must not roll back later Loro edits, a keycheck
//! conflict must freeze the whole-note exchange, one bad revision must not block the book, and a
//! locked edit beats a plaintext unlock revision from the other side.

use super::locked_helpers::*;
use super::*;

/// A locked note on `a`, synced to `b`; both now hold the same locked revision as their base.
fn locked_note_on_both(devices: &TwoDevices, body: &str) -> (Note, MemoryManagedObjectStore) {
    let note = new_plain_note(&devices.a, body);
    lock(&devices.a, &note, &devices.key);
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let remote = sync(&devices.b, remote);
    (note, remote)
}

fn whole_revision_paths(remote: &MemoryManagedObjectStore) -> Vec<String> {
    remote
        .objects()
        .keys()
        .filter(|path| path.contains("/whole/"))
        .cloned()
        .collect()
}

#[test]
fn edit_after_an_unlock_survives_adoption_on_a_device_that_was_still_locked() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices, "omega");

    unlock(&devices.a, &note, &devices.key);
    let remote = sync(&devices.a, remote);
    edit_plain(&devices.a, &note, "omega beta");
    let remote = sync(&devices.a, remote);
    // B's first sync since the unlock: the plain head still says "omega".
    let remote = sync(&devices.b, remote);
    assert_eq!(plaintext_on(&devices.b, &note, &devices.key), "omega beta");

    let remote = sync(&devices.b, remote);
    let remote = sync(&devices.a, remote);
    assert_eq!(plaintext_on(&devices.a, &note, &devices.key), "omega beta");
    let mut fresh = book_at(tmp.path().join("fresh"));
    fresh.metadata.book_id = devices.a.metadata.book_id.clone();
    fresh.save_metadata().unwrap();
    sync(&fresh, remote);
    assert_eq!(plaintext_on(&fresh, &note, &devices.key), "omega beta");
}

#[test]
fn keycheck_conflict_moves_no_locked_note_in_either_direction() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices, "before rotation");
    // Both devices change the PIN independently: every locked note is re-encrypted on each side.
    crate::app::pinlock::change_book_pin(&devices.a, TEST_PIN, "pin chosen on a", None).unwrap();
    crate::app::pinlock::change_book_pin(&devices.b, TEST_PIN, "pin chosen on b", None).unwrap();
    let a_bytes = stored_bytes(&devices.a, &note);
    let b_bytes = stored_bytes(&devices.b, &note);
    let remote = sync(&devices.a, remote);
    let revisions_after_a = whole_revision_paths(&remote);

    let (b_report, remote) = sync_reporting(&devices.b, remote);
    assert!(b_report.pinlock_keycheck_conflict);
    assert!(b_report.uploaded_whole_note_revisions.is_empty());
    assert!(b_report.downloaded_whole_note_revisions.is_empty());
    assert!(b_report.whole_note_conflict_copies.is_empty());
    assert_eq!(stored_bytes(&devices.b, &note), b_bytes);
    assert_eq!(whole_revision_paths(&remote), revisions_after_a);
    // B's own PIN still opens B's copy.
    let key_on_b =
        crate::pinlock::keycheck::verify_pin(&devices.b.root, "pin chosen on b").unwrap();
    assert_eq!(
        plaintext_on(&devices.b, &note, &key_on_b),
        "before rotation"
    );

    sync(&devices.a, remote);
    assert_eq!(stored_bytes(&devices.a, &note), a_bytes);
}

#[test]
fn truncated_head_is_skipped_for_its_note_only_and_repaired_by_its_uploader() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let locked = new_plain_note(&devices.a, "locked text");
    lock(&devices.a, &locked, &devices.key);
    let plain = new_plain_note(&devices.a, "plain text");
    let mut remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let head = whole_revision_paths(&remote).pop().unwrap();
    let good_bytes = remote.get(&head).unwrap();
    remote
        .put(&head, &good_bytes[..good_bytes.len() / 2])
        .unwrap();

    let (b_report, remote) = sync_reporting(&devices.b, remote);
    assert_eq!(b_report.skipped_unverifiable_whole_note_revisions.len(), 1);
    assert!(b_report.skipped_unverifiable_whole_note_revisions[0].starts_with(&head));
    assert!(devices
        .b
        .store
        .read_note_if_exists(&locked.id)
        .unwrap()
        .is_none());
    assert_eq!(plaintext_on(&devices.b, &plain, &devices.key), "plain text");

    let (a_report, remote) = sync_reporting(&devices.a, remote);
    assert_eq!(a_report.uploaded_whole_note_revisions.len(), 1);
    let (b_report, _) = sync_reporting(&devices.b, remote);
    assert!(b_report
        .skipped_unverifiable_whole_note_revisions
        .is_empty());
    assert_eq!(
        stored_bytes(&devices.b, &locked),
        stored_bytes(&devices.a, &locked)
    );
}

#[test]
fn locked_edit_beats_a_plaintext_unlock_revision_and_both_plaintexts_go_to_trash() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices, "UNLOCKED-TEXT");

    unlock(&devices.a, &note, &devices.key);
    let remote = sync(&devices.a, remote);
    edit_plain(&devices.a, &note, "UNLOCKED-TEXT A-AFTER-UNLOCK");
    let remote = sync(&devices.a, remote);
    edit_locked(&devices.b, &note, &devices.key, "B-LOCKED-EDIT", 9_000);
    let (b_report, remote) = sync_reporting(&devices.b, remote);

    assert_eq!(b_report.uploaded_whole_note_revisions.len(), 1);
    assert_eq!(b_report.plaintext_moved_to_sync_trash.len(), 1);
    assert!(sync_trash_contents(&devices.b)
        .iter()
        .any(|text| text.contains("UNLOCKED-TEXT")));
    assert_eq!(
        plaintext_on(&devices.b, &note, &devices.key),
        "B-LOCKED-EDIT"
    );

    let (a_report, _) = sync_reporting(&devices.a, remote);
    assert_eq!(a_report.plaintext_moved_to_sync_trash.len(), 1);
    assert!(sync_trash_contents(&devices.a)
        .iter()
        .any(|text| text.contains("A-AFTER-UNLOCK")));
    assert_eq!(
        plaintext_on(&devices.a, &note, &devices.key),
        "B-LOCKED-EDIT"
    );
    assert_eq!(
        stored_bytes(&devices.a, &note),
        stored_bytes(&devices.b, &note)
    );
}
