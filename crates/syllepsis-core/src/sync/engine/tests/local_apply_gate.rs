//! An editor save that wins the race to the host's lock — landing after the engine decided what to
//! write but before it writes — must survive: every local apply re-checks under the gate and
//! merges or defers instead of overwriting. Each test then runs clean passes to show convergence.

use super::*;
use crate::sync::{DeferralReason, DeferredSyncPath, LocalApplyGate};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;

type UserSave = Box<dyn FnOnce() + Send>;

/// Runs the user save (once) right before the first gated apply after `armed` is set.
struct SaveInjectingGate {
    armed: Arc<AtomicBool>,
    user_save: Mutex<Option<UserSave>>,
}

impl LocalApplyGate for SaveInjectingGate {
    fn run(&self, apply: &mut dyn FnMut() -> CoreResult<()>) -> CoreResult<()> {
        if self.armed.load(SeqCst) {
            if let Some(user_save) = self.user_save.lock().unwrap().take() {
                user_save();
            }
        }
        apply()
    }
}

/// A folder remote that arms the gate when the engine downloads `arm_on_get_of`: for Pull, merge
/// and conflict paths that is the last network read before the path's gated apply.
struct ArmingRemote {
    inner: LocalFolderSync,
    arm_on_get_of: String,
    armed: Arc<AtomicBool>,
}

impl SyncProvider for ArmingRemote {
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
        if path == self.arm_on_get_of {
            self.armed.store(true, SeqCst);
        }
        self.inner.get(path)
    }
    fn current_fingerprint(
        &self,
        path: &str,
    ) -> CoreResult<Option<crate::sync::provider::RemoteFingerprint>> {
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

enum InjectWhen {
    /// Before the pass's first gated apply (no download precedes it, e.g. DeleteLocal).
    FirstGatedApply,
    /// Before the first gated apply after this path is downloaded.
    AfterGetOf(String),
}

enum EngineKind {
    CrdtSidecars,
    HumanReadable,
}

fn racing_engine(
    device: &Device,
    kind: EngineKind,
    inject_when: InjectWhen,
    user_save: UserSave,
) -> SyncEngine {
    let armed = Arc::new(AtomicBool::new(false));
    let arm_on_get_of = match inject_when {
        InjectWhen::FirstGatedApply => {
            armed.store(true, SeqCst);
            String::new()
        }
        InjectWhen::AfterGetOf(path) => path,
    };
    let provider = Box::new(ArmingRemote {
        inner: LocalFolderSync::open(&device.remote, &device.book.root).unwrap(),
        arm_on_get_of,
        armed: armed.clone(),
    });
    let actor = actor_id_for(device.book.root.as_path()).unwrap();
    let root = device.book.root.clone();
    let engine = match kind {
        EngineKind::CrdtSidecars => SyncEngine::new(root, provider, actor, &device.cfg),
        EngineKind::HumanReadable => SyncEngine::new_human_readable_remote(
            root,
            provider,
            actor,
            &device.cfg,
            device.book.metadata.book_id.clone(),
            "",
        ),
    };
    engine.with_local_apply_gate(Arc::new(SaveInjectingGate {
        armed,
        user_save: Mutex::new(Some(user_save)),
    }))
}

fn save_file(path: PathBuf, bytes: String) -> UserSave {
    Box::new(move || std::fs::write(&path, bytes).unwrap())
}

fn hr_sync(device: &Device) -> SyncReport {
    device.human_readable_engine().sync().unwrap()
}

fn deferred_for_local_edit(report: &SyncReport, rel: &str) -> bool {
    report.deferred.contains(&DeferredSyncPath {
        path: rel.to_string(),
        reason: DeferralReason::LocalEditDuringPass,
    })
}

fn assert_not_marked_synced_with(device: &Device, rel: &str, bytes: &str) {
    let provider_name = LocalFolderSync::open(&device.remote, &device.book.root)
        .unwrap()
        .name()
        .to_string();
    let state = SyncState::load(&device.book.root, &provider_name).unwrap();
    assert_ne!(
        state.files.get(rel).map(|file| file.local_hash.clone()),
        Some(content_revision(bytes.as_bytes())),
        "a deferred path must not be recorded as synced"
    );
}

pub(super) fn note_bodies(device: &Device) -> Vec<String> {
    device.book.store.refresh().unwrap();
    let mut bodies: Vec<String> = device
        .book
        .store
        .read_all_notes()
        .unwrap()
        .into_iter()
        .map(|note| note.body)
        .collect();
    bodies.sort();
    bodies
}

/// Clean passes until both devices agree; the final pass on each must be a no-op.
pub(super) fn assert_converges(a: &Device, b: &Device, sync: fn(&Device) -> SyncReport) {
    sync(b);
    sync(a);
    sync(b);
    assert!(sync(a).is_noop(), "a did not converge");
    assert!(sync(b).is_noop(), "b did not converge");
    assert_eq!(note_bodies(a), note_bodies(b));
}

#[test]
fn save_racing_a_pull_write_is_merged_not_overwritten() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();
    let mut remote_edit = a.book.store.read_note(&id).unwrap();
    remote_edit.body = "remote edit".into();
    a.book.save_note(&remote_edit).unwrap();
    a.sync();

    let rel = note_rel(&id);
    let saved = serialized_with_body(&b.book, &id, "saved while the pull waited");
    let report = racing_engine(
        &b,
        EngineKind::CrdtSidecars,
        InjectWhen::AfterGetOf(rel.clone()),
        save_file(note_file(&b.book, &id), saved.clone()),
    )
    .sync()
    .unwrap();

    assert!(!report.pulled.contains(&rel), "{report:?}");
    // Concurrent with A's edit: LWW keeps the newer save live and A's edit as a conflict copy.
    assert!(report.conflicted.contains(&rel), "{report:?}");
    assert_eq!(
        std::fs::read_to_string(note_file(&b.book, &id)).unwrap(),
        saved
    );
    assert!(note_bodies(&b).contains(&"remote edit".to_string()));
    assert_converges(&a, &b, Device::sync);
}

#[test]
fn save_racing_a_remote_delete_is_deferred_not_trashed() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    hr_sync(&a);
    hr_sync(&b);
    // A pulled note has no local sidecar until the next reconcile; build it now so the first
    // gated apply of the racing pass is the trash, not that sidecar write.
    hr_sync(&b);
    b.book.store.refresh().unwrap();
    a.book.delete_note(&id).unwrap();
    hr_sync(&a);

    let rel = note_rel(&id);
    let saved = serialized_with_body(&b.book, &id, "saved while the trash waited");
    let report = racing_engine(
        &b,
        EngineKind::HumanReadable,
        InjectWhen::FirstGatedApply,
        save_file(note_file(&b.book, &id), saved.clone()),
    )
    .sync()
    .unwrap();

    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert!(deferred_for_local_edit(&report, &rel), "{report:?}");
    assert!(!report.is_noop());
    assert_eq!(
        std::fs::read_to_string(note_file(&b.book, &id)).unwrap(),
        saved
    );
    assert_not_marked_synced_with(&b, &rel, &saved);

    // The next pass re-plans the kept edit as a Push, restoring it on A.
    assert!(hr_sync(&b).pushed.contains(&rel));
    assert_converges(&a, &b, hr_sync);
    assert_eq!(
        note_bodies(&a),
        vec!["saved while the trash waited".to_string()]
    );
}

#[test]
fn save_racing_a_note_merge_write_is_deferred_then_merged() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    hr_sync(&a);
    hr_sync(&b);
    b.book.store.refresh().unwrap();
    let mut remote_edit = a.book.store.read_note(&id).unwrap();
    remote_edit.body = "remote edit".into();
    a.book.save_note(&remote_edit).unwrap();
    hr_sync(&a);
    let mut local_edit = b.book.store.read_note(&id).unwrap();
    local_edit.body = "local edit before pass".into();
    b.book.save_note(&local_edit).unwrap();

    let rel = note_rel(&id);
    let saved = serialized_with_body(&b.book, &id, "saved while the merge waited");
    let report = racing_engine(
        &b,
        EngineKind::HumanReadable,
        InjectWhen::AfterGetOf(rel.clone()),
        save_file(note_file(&b.book, &id), saved.clone()),
    )
    .sync()
    .unwrap();

    assert!(deferred_for_local_edit(&report, &rel), "{report:?}");
    assert!(!report.merged.contains(&rel) && !report.conflicted.contains(&rel));
    assert_eq!(
        std::fs::read_to_string(note_file(&b.book, &id)).unwrap(),
        saved
    );
    // The local variant's copy went to disk before the gated live write, outside its hash
    // check, so the deferral kept the pre-save body instead of losing it.
    assert_eq!(
        note_bodies(&b),
        vec![
            "local edit before pass".to_string(),
            "saved while the merge waited".to_string()
        ]
    );
    assert_not_marked_synced_with(&b, &rel, &saved);

    // The next pass merges the save itself (kept as a copy beside the adopted remote body).
    assert!(hr_sync(&b).conflicted.contains(&rel));
    let bodies = note_bodies(&b);
    assert!(bodies.contains(&"saved while the merge waited".to_string()));
    assert!(bodies.contains(&"local edit before pass".to_string()));
    assert_converges(&a, &b, hr_sync);
}

#[test]
fn save_racing_a_conflict_copy_write_is_deferred_then_resolved() {
    let (_tmp, a, b) = two_devices();
    let rel = "data.txt";
    std::fs::write(a.book.root.join(rel), "base").unwrap();
    hr_sync(&a);
    hr_sync(&b);
    std::fs::write(a.book.root.join(rel), "remote edit").unwrap();
    hr_sync(&a);
    std::fs::write(b.book.root.join(rel), "local edit before pass").unwrap();

    let saved = "saved while the conflict waited".to_string();
    let report = racing_engine(
        &b,
        EngineKind::HumanReadable,
        InjectWhen::AfterGetOf(rel.to_string()),
        save_file(b.book.root.join(rel), saved.clone()),
    )
    .sync()
    .unwrap();

    assert!(deferred_for_local_edit(&report, rel), "{report:?}");
    assert!(report.conflicted.is_empty(), "{report:?}");
    assert_eq!(
        std::fs::read_to_string(b.book.root.join(rel)).unwrap(),
        saved
    );
    let conflict_copies = |device: &Device| -> Vec<String> {
        std::fs::read_dir(&device.book.root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("data") && name != rel)
            .collect()
    };
    // The local variant loses to the remote one, so its copy went to disk before the gated live
    // write, outside its hash check: the deferral cannot lose the pre-save bytes.
    let copies_after_deferral: Vec<String> = conflict_copies(&b)
        .into_iter()
        .map(|name| std::fs::read_to_string(b.book.root.join(name)).unwrap())
        .collect();
    assert_eq!(
        copies_after_deferral,
        vec!["local edit before pass".to_string()]
    );
    assert_not_marked_synced_with(&b, rel, &saved);

    assert!(hr_sync(&b).conflicted.contains(&rel.to_string()));
    let mut variants: Vec<String> = conflict_copies(&b)
        .into_iter()
        .chain([rel.to_string()])
        .map(|name| std::fs::read_to_string(b.book.root.join(name)).unwrap())
        .collect();
    variants.sort();
    assert_eq!(
        variants,
        vec![
            "local edit before pass".to_string(),
            "remote edit".to_string(),
            saved
        ]
    );
    assert_converges(&a, &b, hr_sync);
}

#[test]
fn app_save_racing_sidecar_reconcile_keeps_its_own_sidecar() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    let rel = note_rel(&id);
    let sidecar_full = a.book.root.join(sidecar_rel_path(&rel).unwrap());
    // An external edit the step-2 reconcile must fold into the sidecar...
    let external = serialized_with_body(&a.book, &id, "external edit");
    std::fs::write(note_file(&a.book, &id), external).unwrap();
    // ...raced by an in-app save, which rewrites the note and its sidecar together.
    let backend = crate::crdt::select_crdt_backend(&a.cfg);
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let mut app_doc = backend
        .load_document(&actor, &std::fs::read(&sidecar_full).unwrap())
        .unwrap();
    app_doc.set_text("app save");
    let app_sidecar = app_doc.snapshot().unwrap();
    let app_saved = serialized_with_body(&a.book, &id, "app save");
    let (note_path, saved_note, saved_sidecar_path) = (
        note_file(&a.book, &id),
        app_saved.clone(),
        sidecar_full.clone(),
    );
    let user_save: UserSave = Box::new(move || {
        std::fs::write(&note_path, saved_note).unwrap();
        std::fs::write(&saved_sidecar_path, app_sidecar).unwrap();
    });

    let report = racing_engine(
        &a,
        EngineKind::CrdtSidecars,
        InjectWhen::FirstGatedApply,
        user_save,
    )
    .sync()
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(note_file(&a.book, &id)).unwrap(),
        app_saved
    );
    let sidecar_text = backend
        .load_document(&actor, &std::fs::read(&sidecar_full).unwrap())
        .unwrap()
        .text();
    assert_eq!(
        sidecar_text, "app save",
        "a sidecar for the old body replaced the save's"
    );
    // Deferred whole: not pushed with a sidecar torn from its note.
    assert!(deferred_for_local_edit(&report, &rel), "{report:?}");
    assert!(!report.pushed.contains(&rel), "{report:?}");
    assert!(a.sync().pushed.contains(&rel));
    assert_converges(&a, &b, Device::sync);
    assert_eq!(note_bodies(&b), vec!["app save".to_string()]);
}

#[test]
fn note_recreated_while_its_remote_delete_waited_is_deferred_not_deleted() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    hr_sync(&a);
    hr_sync(&b);
    let rel = note_rel(&id);
    let recreated = serialized_with_body(&a.book, &id, "recreated while the delete waited");
    a.book.delete_note(&id).unwrap();

    let report = racing_engine(
        &a,
        EngineKind::HumanReadable,
        InjectWhen::FirstGatedApply,
        save_file(note_file(&a.book, &id), recreated.clone()),
    )
    .sync()
    .unwrap();

    assert!(report.deleted_remote.is_empty(), "{report:?}");
    assert!(deferred_for_local_edit(&report, &rel), "{report:?}");
    assert!(
        a.remote.join(&rel).exists(),
        "the remote note must not be deleted"
    );
    assert_eq!(
        std::fs::read_to_string(note_file(&a.book, &id)).unwrap(),
        recreated
    );

    // The next pass pushes the recreated note over the stale remote copy.
    assert!(hr_sync(&a).pushed.contains(&rel));
    assert_converges(&a, &b, hr_sync);
    assert_eq!(
        note_bodies(&b),
        vec!["recreated while the delete waited".to_string()]
    );
}
