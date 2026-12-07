//! Choosing a sidecar's history against a trusted remote one (see `engine::sidecar_lineage`):
//! fresh clones adopt, a known ancestor is rebased onto, an in-app reseed is rebased, a restored
//! older sidecar never reuses op ids, and a failed remote read defers instead of guessing.

use super::sidecar_loss::sidecar_of;
#[cfg(feature = "loro")]
use super::sidecar_loss::{
    assert_shared_text_not_duplicated, edit_externally, edit_in_app, note_bodies_on,
    sync_until_converged, two_loro_devices_sharing_a_note, PRE_LOSS_PREFIX,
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

/// Reads of one remote path fail once `successful_reads_before_failing` of them have succeeded;
/// everything else passes through. `attempted_reads` counts every read of that path.
struct FailingGetRemote {
    inner: LocalFolderSync,
    failing_path: String,
    successful_reads_before_failing: usize,
    attempted_reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl FailingGetRemote {
    fn new(device: &Device, failing_path: String, successful_reads_before_failing: usize) -> Self {
        FailingGetRemote {
            inner: LocalFolderSync::open(&device.remote, &device.book.root).unwrap(),
            failing_path,
            successful_reads_before_failing,
            attempted_reads: Default::default(),
        }
    }
}

impl SyncProvider for FailingGetRemote {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn resolved_remote_root(&self) -> String {
        self.inner.resolved_remote_root()
    }
    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        self.inner.list(request)
    }
    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
        if path == self.failing_path
            && self.attempted_reads.fetch_add(1, Relaxed) >= self.successful_reads_before_failing
        {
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
        Box::new(FailingGetRemote::new(&a, sidecar_rel, 0)),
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

/// A remote that another device writes to right after this pass lists it: the scripted files are
/// written once, after the first `list`, so every later read in the pass sees newer bytes.
#[cfg(feature = "loro")]
struct ChangedAfterListingRemote {
    inner: LocalFolderSync,
    writes_after_first_listing: std::sync::Mutex<Vec<(PathBuf, Vec<u8>)>>,
}

#[cfg(feature = "loro")]
impl SyncProvider for ChangedAfterListingRemote {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn resolved_remote_root(&self) -> String {
        self.inner.resolved_remote_root()
    }
    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        let listing = self.inner.list(request)?;
        for (path, bytes) in self.writes_after_first_listing.lock().unwrap().drain(..) {
            std::fs::write(path, bytes).unwrap();
        }
        Ok(listing)
    }
    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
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

/// A lost its sidecar and edited externally, and the listing shows the remote A last synced (the
/// known ancestor). B's edit lands between that listing and A's reads. Rebasing A's body onto the
/// bytes read would treat B's revision as the ancestor and delete B's text from A's sidecar; the
/// next pass would then push that deletion. Instead the path is deferred untouched, and the next
/// pass keeps both edits.
#[cfg(feature = "loro")]
#[test]
fn a_remote_edit_between_listing_and_read_defers_the_lineage_choice_and_keeps_both_edits() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    let note_rel = note_rel(&id);
    let sidecar_rel = sidecar_rel_path(&note_rel).unwrap();
    let remote_note = b.remote.join(&note_rel);
    let remote_sidecar = b.remote.join(&sidecar_rel);
    let listed_note = std::fs::read(&remote_note).unwrap();
    let listed_sidecar = std::fs::read(&remote_sidecar).unwrap();
    // B's edit, published and then hidden again until A's listing is taken.
    edit_in_app(&b, &id, |body| format!("{body} B-in-the-window"));
    b.sync();
    let b_note = std::fs::read(&remote_note).unwrap();
    let b_sidecar = std::fs::read(&remote_sidecar).unwrap();
    std::fs::write(&remote_note, &listed_note).unwrap();
    std::fs::write(&remote_sidecar, &listed_sidecar).unwrap();
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    edit_externally(&a, &id, |body| format!("{body} A-after-loss"));
    let racing = SyncEngine::new(
        a.book.root.clone(),
        Box::new(ChangedAfterListingRemote {
            inner: LocalFolderSync::open(&a.remote, &a.book.root).unwrap(),
            writes_after_first_listing: std::sync::Mutex::new(vec![
                (remote_note.clone(), b_note),
                (remote_sidecar.clone(), b_sidecar),
            ]),
        }),
        actor_id_for(a.book.root.as_path()).unwrap(),
        &a.cfg,
    );

    let racing_pass = racing.sync().unwrap();

    assert!(
        racing_pass.deferred.contains(&DeferredSyncPath {
            path: note_rel.clone(),
            reason: DeferralReason::RemoteChangedSinceListing,
        }),
        "{:?}",
        racing_pass.deferred
    );
    assert!(
        !sidecar_of(&a, &id).exists(),
        "no local sidecar is written from unlisted bytes"
    );
    assert!(
        String::from_utf8(std::fs::read(&remote_note).unwrap())
            .unwrap()
            .contains("B-in-the-window"),
        "the remote keeps B's edit"
    );
    sync_until_converged(&a, &b, &id);
    let bodies = note_bodies_on(&a).join("\n");
    assert!(bodies.contains("B-in-the-window"), "{bodies:?}");
    assert!(bodies.contains("A-after-loss"), "{bodies:?}");
}

/// The sidecar pass read the remote sidecar fine, then `merge_note`'s own read of it fails: the
/// path is deferred (not a failed pass) and nothing is merged on missing facts.
#[cfg(feature = "loro")]
#[test]
fn a_failed_remote_sidecar_read_during_the_merge_defers_instead_of_failing_the_pass() {
    let (_tmp, a, b, id) = two_loro_devices_sharing_a_note();
    edit_in_app(&a, &id, |body| format!("A-edit {body}"));
    edit_in_app(&b, &id, |body| format!("{body} B-edit"));
    b.sync();
    let a_body_before = body_of(&a.book, &id);
    // Reads of the sidecar: step 2 folds A's body into a sidecar unchanged since the last sync
    // (no remote read), merge_note's own reconcile then sees a rewritten sidecar and checks its
    // lineage (succeeds), then merge_note's trusted-sidecar read (fails).
    const SIDECAR_READS_BEFORE_THE_MERGE_READ: usize = 1;
    let failing = FailingGetRemote::new(
        &a,
        sidecar_rel_path(&note_rel(&id)).unwrap(),
        SIDECAR_READS_BEFORE_THE_MERGE_READ,
    );
    let attempted_reads = failing.attempted_reads.clone();
    let engine = SyncEngine::new(
        a.book.root.clone(),
        Box::new(failing),
        actor_id_for(a.book.root.as_path()).unwrap(),
        &a.cfg,
    );

    let pass = engine.sync().unwrap();

    assert_eq!(
        attempted_reads.load(Relaxed),
        SIDECAR_READS_BEFORE_THE_MERGE_READ + 1,
        "fixture: the failing read must be merge_note's"
    );
    assert!(
        pass.deferred.contains(&DeferredSyncPath {
            path: note_rel(&id),
            reason: DeferralReason::RemoteReadFailed,
        }),
        "{:?}",
        pass.deferred
    );
    assert_eq!(body_of(&a.book, &id), a_body_before);
    let merged = sync_until_converged(&a, &b, &id);
    assert!(
        merged.contains("A-edit") && merged.contains("B-edit"),
        "{merged:?}"
    );
}

/// An unreadable local sidecar replaced by an adopted remote history is first moved to this
/// device's sync trash, so its bytes stay available for recovery.
#[test]
fn an_unreadable_local_sidecar_is_kept_in_the_sync_trash_when_replaced() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "base.");
    a.sync();
    let unreadable_bytes = b"not a CRDT sidecar".to_vec();
    std::fs::write(sidecar_of(&a, &id), &unreadable_bytes).unwrap();

    a.sync();

    let sidecar_rel = sidecar_rel_path(&note_rel(&id)).unwrap();
    let kept: Vec<_> = crate::sync::list_sync_trash_entries(&a.book.root)
        .unwrap()
        .into_iter()
        .filter(|entry| entry.original_relative_path == sidecar_rel)
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read(&kept[0].path).unwrap(), unreadable_bytes);
    assert_ne!(
        std::fs::read(sidecar_of(&a, &id)).unwrap(),
        unreadable_bytes
    );
}

/// An op-less local sidecar (loaded, empty body) is unrelated to a remote with history, so the
/// merge adopts the remote instead of folding the local body in and duplicating the text; only an
/// op-less remote counts as shared.
#[cfg(feature = "loro")]
#[test]
fn an_op_less_local_sidecar_shares_history_only_with_an_op_less_remote() {
    use crate::sync::engine::sidecar_lineage::LocalSidecar;
    let backend = crate::crdt::select_crdt_backend(&crate::config::SyncConfig {
        crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
        ..Default::default()
    });
    let actor = crate::crdt::ActorId::new("device-a");
    let op_less_local = || LocalSidecar::Loaded {
        document: backend.new_document_with_deterministic_op_ids(&actor, ""),
        file_hash: String::new(),
    };
    let remote_with_history = backend
        .new_document(&crate::crdt::ActorId::new("device-b"), "remote text")
        .snapshot()
        .unwrap();
    let op_less_remote = backend
        .new_document_with_deterministic_op_ids(&crate::crdt::ActorId::new("device-b"), "")
        .snapshot()
        .unwrap();

    assert!(
        !SyncEngine::local_sidecar_shares_history(&op_less_local(), &remote_with_history).unwrap()
    );
    assert!(SyncEngine::local_sidecar_shares_history(&op_less_local(), &op_less_remote).unwrap());
}

/// A read that keeps failing defers the path every pass; once the streak reaches the configured
/// count the report flags it, and the first pass that settles it clears the streak.
#[test]
fn a_path_deferred_pass_after_pass_is_flagged_as_persistently_deferred() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "base.");
    a.sync();
    std::fs::remove_file(sidecar_of(&a, &id)).unwrap();
    let sidecar_rel = sidecar_rel_path(&note_rel(&id)).unwrap();
    let flag_after = a.cfg.persistently_deferred_after_consecutive_passes;
    let failing_pass = || {
        SyncEngine::new(
            a.book.root.clone(),
            Box::new(FailingGetRemote::new(&a, sidecar_rel.clone(), 0)),
            actor_id_for(a.book.root.as_path()).unwrap(),
            &a.cfg,
        )
        .sync()
        .unwrap()
    };

    for _ in 1..flag_after {
        assert!(failing_pass().persistently_deferred.is_empty());
    }
    assert_eq!(failing_pass().persistently_deferred, vec![note_rel(&id)]);
    let settled = a.sync();
    assert!(settled.deferred.is_empty() && settled.persistently_deferred.is_empty());
    let provider_name = LocalFolderSync::open(&a.remote, &a.book.root)
        .unwrap()
        .name()
        .to_string();
    let state = SyncState::load(&a.book.root, &provider_name).unwrap();
    assert!(state.consecutive_deferrals.is_empty());
}
