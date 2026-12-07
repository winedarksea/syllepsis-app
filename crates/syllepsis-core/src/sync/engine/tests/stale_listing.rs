//! Folder listings whose revision a stat cannot vouch for: a same-size rewrite that restores the
//! mtime is still seen (the change token moves), and a memo that does go stale defers its path
//! once, not forever.

use super::*;
use crate::sync::folder_revision_cache::{force_fixed_old_mtime, pin_memo_to_current_metadata};

/// A shares a note with B, and B's edit "hello WORLD" is on the remote with an aged mtime whose
/// revision a listing has memoized. Returns the note id and its remote-relative path.
fn shared_note_with_memoized_remote_edit(a: &Device, b: &Device) -> (crate::id::NoteId, String) {
    let id = add_note(a, "Shared", "hello world");
    a.sync();
    b.sync();
    edit_body(b, &id, "hello world", "hello WORLD");
    b.sync();
    let note_rel = note_rel(&id);
    force_fixed_old_mtime(&b.remote.join(&note_rel));
    b.sync();
    (id, note_rel)
}

/// Another writer rewrites the remote note at the same size and puts the mtime back.
fn rewrite_remote_note_keeping_size_and_mtime(device: &Device, note_rel: &str) {
    let remote_note = device.remote.join(note_rel);
    let listed = std::fs::read_to_string(&remote_note).unwrap();
    std::fs::write(&remote_note, listed.replace("hello WORLD", "hello W0RLD")).unwrap();
    force_fixed_old_mtime(&remote_note);
}

#[cfg(unix)]
#[test]
fn a_same_size_rewrite_with_a_restored_mtime_is_merged_not_overwritten() {
    let (_tmp, a, b) = two_devices();
    let (id, note_rel) = shared_note_with_memoized_remote_edit(&a, &b);
    b.sync(); // B is current, so its own edit plans a push against the memoized revision.
    rewrite_remote_note_keeping_size_and_mtime(&b, &note_rel);
    edit_body(&b, &id, "hello WORLD", "hello WORLD B-edit");

    let pass = b.sync();

    assert!(
        pass.merged.contains(&note_rel) || !pass.conflicted.is_empty(),
        "the remote rewrite must be seen as a remote change: {pass:?}"
    );
    let bodies = note_bodies(&b).join("\n");
    assert!(bodies.contains("W0RLD"), "{bodies:?}");
    assert!(bodies.contains("B-edit"), "{bodies:?}");
}

#[test]
fn a_stale_memoized_revision_defers_once_then_syncs() {
    let (_tmp, a, b) = two_devices();
    let (id, note_rel) = shared_note_with_memoized_remote_edit(&a, &b);
    let memoized_revision = content_revision(&std::fs::read(b.remote.join(&note_rel)).unwrap());
    rewrite_remote_note_keeping_size_and_mtime(&b, &note_rel);
    // As on a platform without a change token: the memo still matches every stat field.
    pin_memo_to_current_metadata(
        &b.remote,
        &b.remote.join(&note_rel),
        &note_rel,
        &memoized_revision,
    );
    // A edits too, so the stale listed revision plans a merge that reads the remote note.
    edit_body(&a, &id, "hello world", "hello world A-edit");

    let first_pass = a.sync();
    assert!(
        first_pass.deferred.contains(&DeferredSyncPath {
            path: note_rel.clone(),
            reason: DeferralReason::RemoteChangedSinceListing,
        }),
        "fixture: the stale listing must reach the bound read: {:?}",
        first_pass.deferred
    );

    let second_pass = a.sync();
    assert!(
        second_pass.deferred.iter().all(|d| d.path != note_rel),
        "{:?}",
        second_pass.deferred
    );
    let bodies = note_bodies(&a).join("\n");
    assert!(bodies.contains("W0RLD"), "{bodies:?}");
    assert!(bodies.contains("A-edit"), "{bodies:?}");
}

fn edit_body(device: &Device, id: &crate::id::NoteId, from: &str, to: &str) {
    device.book.store.refresh().unwrap();
    let mut note = device.book.store.read_note(id).unwrap();
    note.body = note.body.replace(from, to);
    device.book.save_note(&note).unwrap();
}

/// Every note body on the device, conflict copies included.
fn note_bodies(device: &Device) -> Vec<String> {
    device.book.store.refresh().unwrap();
    device
        .book
        .store
        .read_all_notes()
        .unwrap()
        .into_iter()
        .map(|note| note.body)
        .collect()
}
