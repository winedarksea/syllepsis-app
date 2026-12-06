//! Locked notes changed on one side or both: fast-forwards both ways, and conflicts that keep the
//! losing ciphertext as a conflict copy instead of dropping it.

use super::locked_helpers::*;
use super::*;

/// A locked note on `a`, synced to `b`.
fn locked_note_on_both(devices: &TwoDevices) -> (Note, MemoryManagedObjectStore) {
    let note = new_plain_note(&devices.a, "shared");
    lock(&devices.a, &note, &devices.key);
    edit_locked(&devices.a, &note, &devices.key, "v1", 1_000);
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    let remote = sync(&devices.b, remote);
    (note, remote)
}

fn conflict_copy_files(book: &Book) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(&book.root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().ends_with(".md.txt"))
        .collect()
}

#[test]
fn change_on_one_side_fast_forwards_the_other() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices);

    edit_locked(&devices.a, &note, &devices.key, "v2 from a", 2_000);
    let (a_report, remote) = sync_reporting(&devices.a, remote);
    assert_eq!(
        a_report.uploaded_whole_note_revisions.len(),
        1,
        "local-only change uploads"
    );
    let (b_report, remote) = sync_reporting(&devices.b, remote);
    assert_eq!(
        b_report.downloaded_whole_note_revisions.len(),
        1,
        "remote-only change downloads"
    );
    assert_eq!(plaintext_on(&devices.b, &note, &devices.key), "v2 from a");

    edit_locked(&devices.b, &note, &devices.key, "v3 from b", 3_000);
    let remote = sync(&devices.b, remote);
    let (a_report, remote) = sync_reporting(&devices.a, remote);
    assert_eq!(a_report.downloaded_whole_note_revisions.len(), 1);
    assert_eq!(plaintext_on(&devices.a, &note, &devices.key), "v3 from b");

    let (quiet, _) = sync_reporting(&devices.a, remote);
    assert!(quiet.uploaded_whole_note_revisions.is_empty());
    assert!(quiet.downloaded_whole_note_revisions.is_empty());
    assert!(conflict_copy_files(&devices.a).is_empty());
    assert!(conflict_copy_files(&devices.b).is_empty());
}

#[test]
fn both_changed_newer_wins_and_the_older_is_kept_as_a_conflict_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices);
    edit_locked(&devices.a, &note, &devices.key, "newer from a", 5_000);
    edit_locked(&devices.b, &note, &devices.key, "older from b", 4_000);
    let b_loser_bytes = stored_bytes(&devices.b, &note);

    let remote = sync(&devices.a, remote);
    let (b_report, remote) = sync_reporting(&devices.b, remote);

    assert_eq!(b_report.whole_note_conflict_copies.len(), 1);
    assert_eq!(
        plaintext_on(&devices.b, &note, &devices.key),
        "newer from a"
    );
    let copies = conflict_copy_files(&devices.b);
    assert_eq!(copies.len(), 1);
    assert_eq!(
        std::fs::read(&copies[0]).unwrap(),
        b_loser_bytes,
        "loser kept verbatim"
    );
    // The copy is outside the note scan, so the live note's id is still unique and readable.
    devices.b.store.refresh().unwrap();
    assert!(devices.b.store.load_issues().is_empty());

    let (a_report, _) = sync_reporting(&devices.a, remote);
    assert!(a_report.downloaded_whole_note_revisions.is_empty());
    assert_eq!(
        plaintext_on(&devices.a, &note, &devices.key),
        "newer from a"
    );
}

#[test]
fn both_changed_local_newer_wins_and_is_uploaded_over_the_remote() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices);
    edit_locked(&devices.a, &note, &devices.key, "older from a", 4_000);
    edit_locked(&devices.b, &note, &devices.key, "newer from b", 5_000);
    let a_loser_bytes = stored_bytes(&devices.a, &note);

    let remote = sync(&devices.a, remote);
    let (b_report, remote) = sync_reporting(&devices.b, remote);
    assert_eq!(b_report.uploaded_whole_note_revisions.len(), 1);
    let copies = conflict_copy_files(&devices.b);
    assert_eq!(std::fs::read(&copies[0]).unwrap(), a_loser_bytes);

    sync(&devices.a, remote);
    assert_eq!(
        plaintext_on(&devices.a, &note, &devices.key),
        "newer from b"
    );
}

#[test]
fn concurrent_uploads_from_the_same_base_are_detected_as_a_conflict() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let (note, remote) = locked_note_on_both(&devices);
    edit_locked(&devices.a, &note, &devices.key, "a", 6_000);
    edit_locked(&devices.b, &note, &devices.key, "b", 7_000);
    // Both upload against the same head (no compare-and-swap): two immutable revisions land.
    let remote_seen_by_both = remote.clone();
    let after_a = sync(&devices.a, remote_seen_by_both.clone());
    let after_b = sync(&devices.b, remote_seen_by_both);
    let mut merged = after_a.clone();
    for (path, bytes) in after_b.objects() {
        if path.contains("/whole/") {
            merged.put(path, bytes).unwrap();
        }
    }

    let (report, _) = sync_reporting(&devices.a, merged);
    // B's revision is newer and does not descend from A's: A keeps its own as a copy.
    assert_eq!(report.whole_note_conflict_copies.len(), 1);
    assert_eq!(plaintext_on(&devices.a, &note, &devices.key), "b");
}

#[test]
fn keycheck_changed_on_both_sides_is_reported_and_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let devices = two_devices(tmp.path());
    let remote = sync(&devices.a, MemoryManagedObjectStore::default());
    crate::app::pinlock::set_book_pin(&devices.b, "a different pin", None).unwrap();
    let b_keycheck = std::fs::read(layout::pinlock_path(&devices.b.root)).unwrap();

    let (report, _) = sync_reporting(&devices.b, remote);

    assert!(report.pinlock_keycheck_conflict);
    assert_eq!(
        std::fs::read(layout::pinlock_path(&devices.b.root)).unwrap(),
        b_keycheck
    );
}
