//! Choosing a sidecar's history against a trusted remote one (see `engine::sidecar_lineage`):
//! fresh clones adopt, a known ancestor is rebased onto, an in-app reseed is rebased, a restored
//! older sidecar never reuses op ids, and a failed remote read defers instead of guessing.

use super::sidecar_loss::sidecar_of;
#[cfg(feature = "loro")]
use super::sidecar_loss::{
    assert_shared_text_not_duplicated, edit_externally, edit_in_app, sync_until_converged,
    two_loro_devices_sharing_a_note, PRE_LOSS_PREFIX,
};
use super::*;

/// An editor save through `update_note`, which folds the body into the sidecar (reseeding it
/// when missing) without seeing the remote.
#[cfg(feature = "loro")]
fn save_through_the_editor(device: &Device, id: &crate::id::NoteId, body: impl Fn(&str) -> String) {
    device.book.store.refresh().unwrap();
    let mut dto = crate::app::commands::get_note(&device.book, id.as_str()).unwrap();
    dto.baseline_body = Some(dto.body.clone());
    dto.body = body(&dto.body);
    crate::app::commands::update_note(&device.book, dto).unwrap();
}

/// B holds a copy of A's note file (a cloned book folder): no sidecar, no sync state.
#[cfg(feature = "loro")]
#[test]
fn a_fresh_clone_adopts_the_remote_history_instead_of_seeding_its_own() {
    let (_tmp, a, b) = two_devices_with(SyncConfig {
        crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
        ..SyncConfig::default()
    });
    let id = add_note(&a, "shared", "base.");
    a.sync();
    std::fs::copy(note_file(&a.book, &id), note_file(&b.book, &id)).unwrap();
    b.book.store.refresh().unwrap();

    let clone_pass = b.sync();

    assert!(
        clone_pass.rebuilt_sidecars.is_empty(),
        "{:?}",
        clone_pass.rebuilt_sidecars
    );
    let backend = crate::crdt::select_crdt_backend(&b.cfg);
    let actor = actor_id_for(b.book.root.as_path()).unwrap();
    let b_doc = backend
        .load_document(&actor, &std::fs::read(sidecar_of(&b, &id)).unwrap())
        .unwrap();
    assert!(b_doc
        .shares_history_with(&std::fs::read(sidecar_of(&a, &id)).unwrap())
        .unwrap());
    edit_in_app(&a, &id, |body| format!("A-first {body}"));
    edit_in_app(&b, &id, |body| format!("{body} B-second"));
    let merged = sync_until_converged(&a, &b, &id);
    assert_eq!(merged.matches("base.").count(), 1, "{merged:?}");
    assert!(
        merged.contains("A-first") && merged.contains("B-second"),
        "{merged:?}"
    );
}

/// A lost its sidecar and edited externally; the remote is still what A last synced, so A's body
/// descends from it and is applied on top of the remote history.
#[cfg(feature = "loro")]
#[test]
fn a_lost_sidecar_under_an_unchanged_remote_rebases_the_local_edit() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    edit_externally(&a, &id, |body| format!("{body} A-after-loss"));

    let a_pass = a.sync();

    assert!(
        a_pass.rebuilt_sidecars.is_empty(),
        "{:?}",
        a_pass.rebuilt_sidecars
    );
    assert!(a_pass.conflicted.is_empty(), "{:?}", a_pass.conflicted);
    edit_in_app(&b, &id, |body| format!("B-edit {body}"));
    let merged = sync_until_converged(&a, &b, &id);
    assert!(
        merged.contains("A-after-loss") && merged.contains("B-edit"),
        "{merged:?}"
    );
    assert_shared_text_not_duplicated(&merged);
}

/// The editor's save reseeds a lost sidecar as an unrelated history. The next pass sees the
/// unrelated sidecar against an unchanged remote and rebases the seed onto the remote history.
#[cfg(feature = "loro")]
#[test]
fn an_in_app_reseed_is_rebased_onto_the_remote_history() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    save_through_the_editor(&a, &id, |body| format!("{body} A-saved-after-loss"));
    let remote_sidecar =
        std::fs::read(b.remote.join(sidecar_rel_path(&note_rel(&id)).unwrap())).unwrap();
    let backend = crate::crdt::select_crdt_backend(&a.cfg);
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let seeded = backend
        .load_document(&actor, &std::fs::read(sidecar_of(&a, &id)).unwrap())
        .unwrap();
    assert!(
        !seeded.shares_history_with(&remote_sidecar).unwrap(),
        "fixture: the save must have reseeded an unrelated history"
    );

    a.sync();

    let rebased = backend
        .load_document(&actor, &std::fs::read(sidecar_of(&a, &id)).unwrap())
        .unwrap();
    assert!(rebased.shares_history_with(&remote_sidecar).unwrap());
    edit_in_app(&b, &id, |body| format!("B-edit {body}"));
    let merged = sync_until_converged(&a, &b, &id);
    assert!(
        merged.contains("A-saved-after-loss") && merged.contains("B-edit"),
        "{merged:?}"
    );
    assert_shared_text_not_duplicated(&merged);
}

/// A's note and sidecar are restored from a backup taken before a later, already-synced edit.
/// After a relaunch A edits offline while B edits too. A's offline edit must not reuse the op
/// ids of that later edit (same device, same epoch): peers would skip it and diverge or tear.
#[cfg(feature = "loro")]
#[test]
fn a_restored_older_sidecar_edited_after_a_relaunch_merges_without_loss_or_duplication() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    let backed_up_note = std::fs::read(note_file(&a.book, &id)).unwrap();
    let backed_up_sidecar = std::fs::read(sidecar_of(&a, &id)).unwrap();
    save_through_the_editor(&a, &id, |body| format!("{body} A-after-backup"));
    sync_until_converged(&a, &b, &id);

    std::fs::write(note_file(&a.book, &id), &backed_up_note).unwrap();
    std::fs::write(sidecar_of(&a, &id), &backed_up_sidecar).unwrap();
    crate::crdt::loro_peer::simulate_app_relaunch_on_this_thread();
    save_through_the_editor(&a, &id, |body| format!("A-offline {body}"));
    edit_in_app(&b, &id, |body| format!("{body} B-concurrent-edit"));
    b.sync();

    let merged = sync_until_converged(&a, &b, &id);
    for once in [
        "A-offline",
        "A-after-backup",
        "B-concurrent-edit",
        PRE_LOSS_PREFIX,
        "base.",
    ] {
        assert_eq!(merged.matches(once).count(), 1, "{once:?} in {merged:?}");
    }
}

/// Reads of one remote path fail; everything else passes through.
struct FailingGetRemote {
    inner: LocalFolderSync,
    failing_path: String,
}

impl SyncProvider for FailingGetRemote {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        self.inner.list(request)
    }
    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
        if path == self.failing_path {
            return Err(crate::error::CoreError::Sync(
                "scripted read failure".into(),
            ));
        }
        self.inner.get(path)
    }
    fn current_fingerprint(&self, path: &str) -> CoreResult<Option<RemoteFingerprint>> {
        self.inner.current_fingerprint(path)
    }
    fn put_if_remote_unchanged(
        &self,
        path: &str,
        bytes: &[u8],
        expected: &RemoteExpectation,
    ) -> CoreResult<PutOutcome> {
        self.inner.put_if_remote_unchanged(path, bytes, expected)
    }
    fn delete_if_remote_unchanged(
        &self,
        path: &str,
        expected: &RemoteExpectation,
    ) -> CoreResult<DeleteOutcome> {
        self.inner.delete_if_remote_unchanged(path, expected)
    }
}

#[test]
fn a_failed_remote_sidecar_read_defers_the_lost_sidecar_to_the_next_pass() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "base.");
    a.sync();
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    let sidecar_rel = sidecar_rel_path(&note_rel(&id)).unwrap();
    let failing = SyncEngine::new(
        a.book.root.clone(),
        Box::new(FailingGetRemote {
            inner: LocalFolderSync::open(&a.remote, &a.book.root).unwrap(),
            failing_path: sidecar_rel,
        }),
        actor_id_for(a.book.root.as_path()).unwrap(),
        &a.cfg,
    );

    let deferred_pass = failing.sync().unwrap();

    assert_eq!(
        deferred_pass.deferred,
        vec![DeferredSyncPath {
            path: note_rel(&id),
            reason: DeferralReason::RemoteReadFailed,
        }]
    );
    assert!(deferred_pass.rebuilt_sidecars.is_empty());
    assert!(
        !sidecar_of(&a, &id).exists(),
        "nothing decided on missing facts"
    );
    let next_pass = a.sync();
    assert!(
        next_pass.rebuilt_sidecars.is_empty(),
        "{:?}",
        next_pass.rebuilt_sidecars
    );
    assert!(
        sidecar_of(&a, &id).exists(),
        "the next pass adopts the remote copy"
    );
}
