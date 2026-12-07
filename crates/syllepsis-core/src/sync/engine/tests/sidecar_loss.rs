//! A device losing its CRDT sidecar (deleted, wiped, restored from an old backup) while peers
//! still hold the history. The replacement must live in a fresh op-id space (reusing the device's
//! old op ids for different text makes peers silently skip the new ops and diverge), and should
//! adopt the shared history when the remote has it, so merging does not duplicate the body.

use super::*;

/// Enough alternating passes for every merge, pull and re-push between two devices to settle.
#[cfg(feature = "loro")]
pub(super) const SYNC_ROUNDS_TO_QUIESCE: usize = 4;

pub(super) fn sidecar_of(device: &Device, id: &crate::id::NoteId) -> PathBuf {
    crate::storage::layout::crdt_sidecar_path(device.book.root.as_path(), id)
}

#[cfg(feature = "loro")]
pub(super) fn edit_in_app(device: &Device, id: &crate::id::NoteId, body: impl Fn(&str) -> String) {
    device.book.store.refresh().unwrap();
    let mut note = device.book.store.read_note(id).unwrap();
    note.body = body(&note.body);
    device.book.save_note(&note).unwrap();
}

/// Rewrite the body in the markdown file directly, as an external editor would: the app's save
/// path (which reseeds a missing sidecar itself) never sees it, so the sync engine meets the loss.
#[cfg(feature = "loro")]
pub(super) fn edit_externally(
    device: &Device,
    id: &crate::id::NoteId,
    body: impl Fn(&str) -> String,
) {
    device.book.store.refresh().unwrap();
    let old_body = body_of(&device.book, id);
    let path = device
        .book
        .root
        .join(crate::storage::layout::note_filename(id));
    let raw = std::fs::read_to_string(&path).unwrap();
    // The body follows the frontmatter, so its last occurrence is the body itself.
    let body_start = raw.rfind(&old_body).expect("body is in the note file");
    let rewritten = format!(
        "{}{}{}",
        &raw[..body_start],
        body(&old_body),
        &raw[body_start + old_body.len()..]
    );
    std::fs::write(&path, rewritten).unwrap();
    device.book.store.refresh().unwrap();
}

/// Sync both devices until quiet, then return the (asserted equal) body.
#[cfg(feature = "loro")]
pub(super) fn sync_until_converged(a: &Device, b: &Device, id: &crate::id::NoteId) -> String {
    for _ in 0..SYNC_ROUNDS_TO_QUIESCE {
        a.sync();
        b.sync();
    }
    a.book.store.refresh().unwrap();
    b.book.store.refresh().unwrap();
    let body_a = body_of(&a.book, id);
    assert_eq!(body_a, body_of(&b.book, id), "replicas diverged");
    body_a
}

#[cfg(feature = "loro")]
#[derive(Clone, Copy, PartialEq)]
enum SidecarLoss {
    /// Only A's local sidecar is gone and A syncs before editing, so the trusted remote copy
    /// matches A's body and is adopted.
    RemoteCopyToAdopt,
    /// The remote sidecar is gone too, so A can only reseed from the markdown body.
    RemoteCopyAlsoLost,
    /// Only the local one is gone, and an in-app save lands before sync runs, so the pass meets
    /// a local edit on top of the loss while the remote is still what A last synced.
    ReseededByInAppSave,
}

/// A's sidecar is lost, then both devices edit; A syncs first so B must merge A's replacement
/// into the history it holds (B pulling it wholesale would hide an op-id clash). Asserts
/// convergence, that every edit survives untorn, and that edits after the merge (when peers are
/// re-derived from the merged epoch) stay convergent. Returns the final body.
#[cfg(feature = "loro")]
fn lose_a_sidecar_then_edit_on_both_devices(
    a: &Device,
    b: &Device,
    id: &crate::id::NoteId,
    loss: SidecarLoss,
    round: &str,
) -> String {
    std::fs::remove_file(sidecar_of(a, id)).unwrap();
    if loss == SidecarLoss::RemoteCopyAlsoLost {
        let remote_sidecar = b.remote.join(
            crate::sync::sidecar_rel_path(&crate::storage::layout::note_filename(id)).unwrap(),
        );
        std::fs::remove_file(remote_sidecar).unwrap();
    }
    if loss == SidecarLoss::RemoteCopyToAdopt {
        let adopting_pass = a.sync();
        assert!(
            adopting_pass.rebuilt_sidecars.is_empty(),
            "adopting the remote sidecar is not a rebuild: {:?}",
            adopting_pass.rebuilt_sidecars
        );
        assert!(sidecar_of(a, id).exists(), "remote sidecar adopted");
    }
    let a_edit = format!("A-after-loss-{round}");
    let b_edit = format!("B-concurrent-{round}");
    match loss {
        SidecarLoss::ReseededByInAppSave => edit_in_app(a, id, |body| format!("{body} {a_edit}")),
        _ => edit_externally(a, id, |body| format!("{body} {a_edit}")),
    }
    edit_in_app(b, id, |body| format!("{b_edit} {body}"));

    let a_report = a.sync();
    let reported_rebuilt = a_report
        .rebuilt_sidecars
        .contains(&crate::storage::layout::note_filename(id));
    match loss {
        SidecarLoss::RemoteCopyToAdopt => assert!(!reported_rebuilt, "sidecar was already adopted"),
        SidecarLoss::RemoteCopyAlsoLost => assert!(reported_rebuilt, "the reseed must be reported"),
        SidecarLoss::ReseededByInAppSave => {}
    }

    let merged = sync_until_converged(a, b, id);
    assert!(
        merged.contains(&a_edit),
        "A's post-loss edit lost: {merged:?}"
    );
    if loss == SidecarLoss::RemoteCopyAlsoLost {
        // A's reseed shares no history with B's sidecar and B cannot know which edits A's body
        // already holds, so B adopts A's history and keeps its own body as a conflict copy.
        assert!(
            note_bodies_on(b).iter().any(|body| body.contains(&b_edit)),
            "B's edit lost: {merged:?}"
        );
    } else {
        assert!(merged.contains(&b_edit), "B's edit lost: {merged:?}");
    }

    let a_later = format!("A-later-{round}");
    let b_later = format!("B-later-{round}");
    edit_in_app(a, id, |body| format!("{body} {a_later}"));
    edit_in_app(b, id, |body| format!("{b_later} {body}"));
    let later = sync_until_converged(a, b, id);
    assert!(later.contains(&a_later), "A's later edit lost: {later:?}");
    assert!(later.contains(&b_later), "B's later edit lost: {later:?}");
    assert_no_edit_was_torn_apart(&later);
    later
}

/// Every edit marker must still carry its round suffix. A reused op id hands B's copy of A's
/// old ops different characters, which surfaces as edits split mid-word (seen on the
/// pre-fix code as `"... A-after-loss- A-after-loss-first ..."`).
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

/// Every readable note body on `device` (the live notes and any conflict copies).
#[cfg(feature = "loro")]
pub(super) fn note_bodies_on(device: &Device) -> Vec<String> {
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

/// The text both devices shared before the loss appears exactly once.
#[cfg(feature = "loro")]
pub(super) fn assert_shared_text_not_duplicated(body: &str) {
    for shared in [PRE_LOSS_PREFIX, "base."] {
        assert_eq!(
            body.matches(shared).count(),
            1,
            "{shared:?} duplicated in {body:?}"
        );
    }
}

#[cfg(feature = "loro")]
pub(super) const PRE_LOSS_PREFIX: &str = "A-before-loss prepended:";

#[cfg(feature = "loro")]
pub(super) fn two_loro_devices_sharing_a_note(
) -> (tempfile::TempDir, Device, Device, crate::id::NoteId) {
    let (tmp, a, b) = two_devices_with(SyncConfig {
        crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
        ..SyncConfig::default()
    });
    let id = add_note(&a, "shared", "base.");
    a.sync();
    b.sync();
    // A prepends (not appends) before the loss, so a reseed reusing A's old op ids would put
    // them on different characters than the ones B already holds under those ids.
    edit_in_app(&a, &id, |body| format!("{PRE_LOSS_PREFIX} {body}"));
    sync_until_converged(&a, &b, &id);
    (tmp, a, b, id)
}

#[cfg(feature = "loro")]
#[test]
fn a_lost_sidecar_adopts_the_remote_history_without_duplicating_text() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    let body = lose_a_sidecar_then_edit_on_both_devices(
        &a,
        &b,
        &id,
        SidecarLoss::RemoteCopyToAdopt,
        "first",
    );
    assert_shared_text_not_duplicated(&body);
}

#[cfg(feature = "loro")]
#[test]
fn a_sidecar_lost_twice_adopts_the_remote_history_both_times() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    for round in ["first", "second"] {
        let body = lose_a_sidecar_then_edit_on_both_devices(
            &a,
            &b,
            &id,
            SidecarLoss::RemoteCopyToAdopt,
            round,
        );
        assert_shared_text_not_duplicated(&body);
    }
}

/// With no remote sidecar to adopt, the reseeded history is unrelated to B's, so the merge may
/// keep both copies of the shared text. Accepted: every edit survives and replicas converge.
#[cfg(feature = "loro")]
#[test]
fn a_lost_sidecar_with_no_remote_copy_reseeds_and_still_converges() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    lose_a_sidecar_then_edit_on_both_devices(&a, &b, &id, SidecarLoss::RemoteCopyAlsoLost, "first");
}

/// An in-app save after the loss, before sync runs. The remote is still what A last synced, so
/// the next pass rebases A's body onto the remote history instead of pushing an unrelated one.
/// Twice, so the second round must not reuse the first's op ids either.
#[cfg(feature = "loro")]
#[test]
fn a_sidecar_lost_before_in_app_saves_twice_is_rebased_without_duplicating_text() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    for round in ["first", "second"] {
        let body = lose_a_sidecar_then_edit_on_both_devices(
            &a,
            &b,
            &id,
            SidecarLoss::ReseededByInAppSave,
            round,
        );
        assert_shared_text_not_duplicated(&body);
    }
}

/// B's edit reached the remote; A then lost its sidecar and edited locally. Diffing A's body
/// onto the remote history would delete B's edit, and reseeding would splice two copies of the
/// text together; the ancestor is unknown, so A adopts the remote history and keeps its own body
/// as a conflict copy. Both edits survive, nothing is duplicated, nothing is reported rebuilt.
#[cfg(feature = "loro")]
#[test]
fn a_lost_sidecar_with_a_local_edit_never_drops_a_remote_edit_it_has_not_seen() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    edit_in_app(&b, &id, |body| format!("{body} B-synced-edit-X"));
    b.sync();
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    edit_externally(&a, &id, |body| format!("A-local-edit {body}"));

    let a_report = a.sync();
    assert!(
        a_report.rebuilt_sidecars.is_empty(),
        "{:?}",
        a_report.rebuilt_sidecars
    );
    assert_eq!(
        a_report.conflicted,
        vec![crate::storage::layout::note_filename(&id)]
    );
    let merged = sync_until_converged(&a, &b, &id);
    assert!(
        merged.contains("B-synced-edit-X"),
        "B's edit lost: {merged:?}"
    );
    assert_shared_text_not_duplicated(&merged);
    for device in [&a, &b] {
        assert!(
            note_bodies_on(device)
                .iter()
                .any(|body| body.starts_with("A-local-edit ")),
            "A's edit must survive as a conflict copy on both devices"
        );
    }
}

#[test]
fn a_lost_sidecar_matching_the_remote_is_adopted_not_reported_as_rebuilt() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "base.");
    let first = a.sync();
    assert!(
        first.rebuilt_sidecars.is_empty(),
        "a never-synced note's first sidecar is not a rebuild: {:?}",
        first.rebuilt_sidecars
    );

    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    let adopted = a.sync();
    assert!(
        adopted.rebuilt_sidecars.is_empty(),
        "{:?}",
        adopted.rebuilt_sidecars
    );
    assert!(
        sidecar_of(&a, &id).exists(),
        "sidecar restored from the remote"
    );
}

#[test]
fn a_lost_sidecar_with_no_remote_copy_is_reported_as_rebuilt() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "base.");
    a.sync();

    let note_rel = crate::storage::layout::note_filename(&id);
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    std::fs::remove_file(
        a.remote
            .join(crate::sync::sidecar_rel_path(&note_rel).unwrap()),
    )
    .unwrap();
    let after_loss = a.sync();
    assert_eq!(after_loss.rebuilt_sidecars, vec![note_rel]);
    assert!(
        sidecar_of(&a, &id).exists(),
        "sidecar reseeded from markdown"
    );
}
