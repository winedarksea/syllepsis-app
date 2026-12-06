//! A device losing its CRDT sidecar (deleted, wiped, restored from an old backup) while peers
//! still hold the history. The reseeded sidecar must live in a fresh op-id space: reusing the
//! device's old op ids for different text makes peers silently skip the new ops and diverge.

use super::*;

fn sidecar_of(device: &Device, id: &crate::id::NoteId) -> PathBuf {
    crate::storage::layout::crdt_sidecar_path(device.book.root.as_path(), id)
}

#[cfg(feature = "loro")]
fn edit(device: &Device, id: &crate::id::NoteId, body: impl Fn(&str) -> String) {
    device.book.store.refresh().unwrap();
    let mut note = device.book.store.read_note(id).unwrap();
    note.body = body(&note.body);
    device.book.save_note(&note).unwrap();
}

/// Sync both devices until quiet, then return the (asserted equal) body.
#[cfg(feature = "loro")]
fn sync_until_converged(a: &Device, b: &Device, id: &crate::id::NoteId) -> String {
    for _ in 0..4 {
        a.sync();
        b.sync();
    }
    a.book.store.refresh().unwrap();
    b.book.store.refresh().unwrap();
    let body_a = body_of(&a.book, id);
    assert_eq!(body_a, body_of(&b.book, id), "replicas diverged");
    body_a
}

/// Delete A's sidecar, then both devices edit before A's next sync merges the shared history
/// back in. Asserts convergence, that both edits survive, and that edits after the merge (which
/// is when A's peer id is re-derived from the merged epoch) stay convergent.
#[cfg(feature = "loro")]
fn lose_a_sidecar_then_edit_on_both_devices(
    a: &Device,
    b: &Device,
    id: &crate::id::NoteId,
    round: &str,
) {
    std::fs::remove_file(sidecar_of(a, id)).unwrap();
    let a_edit = format!("A-after-loss-{round}");
    let b_edit = format!("B-concurrent-{round}");
    edit(a, id, |body| format!("{body} {a_edit}"));
    edit(b, id, |body| format!("{b_edit} {body}"));
    // A publishes its reseeded sidecar first, so B must merge it into the history it holds
    // (B pulling it wholesale would hide an op-id clash).
    a.sync();

    let merged = sync_until_converged(a, b, id);
    assert!(
        merged.contains(&a_edit),
        "A's post-loss edit lost: {merged:?}"
    );
    assert!(merged.contains(&b_edit), "B's edit lost: {merged:?}");

    let a_later = format!("A-later-{round}");
    let b_later = format!("B-later-{round}");
    edit(a, id, |body| format!("{body} {a_later}"));
    edit(b, id, |body| format!("{b_later} {body}"));
    let later = sync_until_converged(a, b, id);
    assert!(later.contains(&a_later), "A's later edit lost: {later:?}");
    assert!(later.contains(&b_later), "B's later edit lost: {later:?}");
    assert_no_edit_was_torn_apart(&later);
}

/// Every edit marker must still carry its round suffix. A reused op id hands B's copy of A's
/// old ops different characters, which surfaces as edits split mid-word (seen on the
/// pre-fix code as `"... A-after-loss- A-after-loss-first ..."`). Duplicated whole fragments
/// are expected: a reseed from text is concurrent with the lost history.
#[cfg(feature = "loro")]
fn assert_no_edit_was_torn_apart(body: &str) {
    for marker in ["A-after-loss-", "B-concurrent-", "A-later-", "B-later-"] {
        for (index, _) in body.match_indices(marker) {
            let suffix = &body[index + marker.len()..];
            assert!(
                suffix.starts_with("first") || suffix.starts_with("second"),
                "edit {marker:?} torn apart in {body:?}"
            );
        }
    }
}

#[cfg(feature = "loro")]
fn two_loro_devices_sharing_a_note() -> (tempfile::TempDir, Device, Device, crate::id::NoteId) {
    let (tmp, a, b) = two_devices_with(SyncConfig {
        crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
        ..SyncConfig::default()
    });
    let id = add_note(&a, "shared", "base.");
    a.sync();
    b.sync();
    // A prepends (not appends) before the loss, so a reseed reusing A's old op ids would put
    // them on different characters than the ones B already holds under those ids.
    edit(&a, &id, |body| format!("A-before-loss prepended: {body}"));
    sync_until_converged(&a, &b, &id);
    (tmp, a, b, id)
}

#[cfg(feature = "loro")]
#[test]
fn loro_peers_converge_after_a_device_loses_its_sidecar() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    lose_a_sidecar_then_edit_on_both_devices(&a, &b, &id, "first");
}

#[cfg(feature = "loro")]
#[test]
fn loro_peers_converge_after_a_device_loses_its_sidecar_twice() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    lose_a_sidecar_then_edit_on_both_devices(&a, &b, &id, "first");
    lose_a_sidecar_then_edit_on_both_devices(&a, &b, &id, "second");
}

#[test]
fn a_missing_previously_synced_sidecar_is_reported_as_rebuilt() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "base.");
    let first = a.sync();
    assert!(
        first.rebuilt_sidecars.is_empty(),
        "a never-synced note's first sidecar is not a rebuild: {:?}",
        first.rebuilt_sidecars
    );

    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    let after_loss = a.sync();
    assert_eq!(
        after_loss.rebuilt_sidecars,
        vec![crate::storage::layout::note_filename(&id)]
    );
    assert!(
        sidecar_of(&a, &id).exists(),
        "sidecar reseeded from markdown"
    );
}
