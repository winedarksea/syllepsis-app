//! Sync must never destroy local notes on the strength of a missing, empty or stale remote view:
//! missing/empty remotes fail the pass, remote deletions go to the sync trash, editor saves made
//! mid-pass survive Pull and DeleteLocal, symlink cycles terminate, and escaping paths are refused.

use super::*;
use crate::sync::{move_to_sync_trash, sync_trash_dir};

mod mass_deletion_refusal;

/// A folder remote that runs `during_list` right after listing — i.e. after the engine has taken
/// its local fingerprints but before it applies the plan: the window an editor save can hit.
struct EditDuringListRemote {
    inner: LocalFolderSync,
    during_list: Box<dyn Fn() + Send>,
}

impl SyncProvider for EditDuringListRemote {
    fn name(&self) -> &str {
        self.inner.name()
    }
    fn resolved_remote_root(&self) -> String {
        self.inner.resolved_remote_root()
    }
    fn list(&self, request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        let listed = self.inner.list(request);
        (self.during_list)();
        listed
    }
    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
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

fn engine_editing_during_list(device: &Device, file: PathBuf, contents: String) -> SyncEngine {
    let provider = EditDuringListRemote {
        inner: LocalFolderSync::open(&device.remote, &device.book.root).unwrap(),
        during_list: Box::new(move || std::fs::write(&file, &contents).unwrap()),
    };
    let actor = actor_id_for(device.book.root.as_path()).unwrap();
    SyncEngine::new(
        device.book.root.clone(),
        Box::new(provider),
        actor,
        &device.cfg,
    )
}

#[test]
fn missing_remote_root_fails_the_pass_and_keeps_every_note() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "keep", "precious");
    a.sync();

    let engine = a.engine(); // opened while the folder is still mounted
    std::fs::remove_dir_all(&a.remote).unwrap(); // ...then the drive goes away
    assert!(engine.sync().is_err());
    assert!(LocalFolderSync::open(&a.remote, &a.book.root).is_err());
    assert!(
        !a.remote.exists(),
        "opening must not create a stand-in folder"
    );
    assert_eq!(body_of(&a.book, &id), "precious");
}

#[test]
fn empty_remote_with_prior_sync_state_refuses_the_whole_pass() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "keep", "precious");
    a.sync();

    // Same provider, now pointed at (or showing) an empty folder.
    std::fs::remove_dir_all(&a.remote).unwrap();
    std::fs::create_dir_all(&a.remote).unwrap();
    let err = a.engine().sync().unwrap_err().to_string();
    assert!(err.contains("remote is empty"), "{err}");

    assert!(note_file(&a.book, &id).exists());
    assert_eq!(body_of(&a.book, &id), "precious");
    assert!(
        !sync_trash_dir(&a.book.root).exists(),
        "refused, not trashed"
    );
}

/// An engine for `device` whose remote is `remote_folder` instead of the device's usual one. The
/// folder provider's name does not depend on the folder, so both share one state file.
fn engine_for_folder(device: &Device, remote_folder: &Path) -> SyncEngine {
    let provider = Box::new(LocalFolderSync::open(remote_folder, &device.book.root).unwrap());
    let actor = actor_id_for(device.book.root.as_path()).unwrap();
    SyncEngine::new(device.book.root.clone(), provider, actor, &device.cfg)
}

/// The state recorded against the first folder says nothing about another one: the pass starts
/// from empty state, which plans no deletions, so it pushes instead of trashing.
#[test]
fn state_recorded_against_another_folder_never_deletes() {
    let (tmp, a, _b) = two_devices();
    let ids: Vec<_> = (0..5)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();

    // Sync re-pointed at another folder that holds one file but none of this book's notes.
    let unrelated_folder = tmp.path().join("unrelated-remote");
    std::fs::create_dir_all(&unrelated_folder).unwrap();
    std::fs::write(unrelated_folder.join("readme.txt"), b"someone else's file").unwrap();
    let report = engine_for_folder(&a, &unrelated_folder).sync().unwrap();
    assert!(
        report.pushed.iter().filter(|p| p.ends_with(".md")).count() >= ids.len(),
        "{report:?}"
    );

    for (n, id) in ids.iter().enumerate() {
        assert_eq!(body_of(&a.book, id), format!("body {n}"));
    }
    assert!(
        !sync_trash_dir(&a.book.root).exists(),
        "nothing was deleted"
    );
}

/// The same folder typed with a trailing slash or a `..` detour is the same remote: the state
/// recorded against it still applies, so a remote deletion propagates instead of the note being
/// pushed back as if both sides were new.
#[test]
fn the_same_folder_spelled_differently_keeps_its_sync_state() {
    let (_tmp, a, _b) = two_devices();
    let ids: Vec<_> = (0..5)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();
    let canonical_remote = a.remote.canonicalize().unwrap().display().to_string();
    let recorded = SyncState::load(&a.book.root, crate::sync::LOCAL_FOLDER_ID).unwrap();
    assert_eq!(
        recorded.remote_root.as_deref(),
        Some(canonical_remote.as_str())
    );

    let with_trailing_slash = PathBuf::from(format!("{}/", a.remote.display()));
    assert!(engine_for_folder(&a, &with_trailing_slash)
        .sync()
        .unwrap()
        .is_noop());

    std::fs::remove_file(a.remote.join(note_rel(&ids[0]))).unwrap();
    let detour = a.remote.join("..").join("remote");
    let report = engine_for_folder(&a, &detour).sync().unwrap();
    assert_eq!(report.deleted_local, vec![note_rel(&ids[0])], "{report:?}");
    assert!(report.pushed.is_empty(), "{report:?}");
}

#[test]
fn a_few_remote_deletions_in_a_larger_book_still_reach_the_sync_trash() {
    let (_tmp, a, b) = two_devices();
    let ids: Vec<_> = (0..6)
        .map(|n| add_note(&a, &format!("note {n}"), &format!("body {n}")))
        .collect();
    a.sync();
    b.sync();

    a.book.delete_note(&ids[0]).unwrap();
    a.book.delete_note(&ids[1]).unwrap();
    a.sync();
    let report = b.sync();

    assert_eq!(report.deleted_local.len(), 2, "{report:?}");
}

#[test]
fn remote_deletion_moves_the_local_note_to_the_sync_trash() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "doomed", "recoverable body");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();
    let original_bytes = std::fs::read(note_file(&b.book, &id)).unwrap();

    a.book.delete_note(&id).unwrap();
    a.sync();
    let report = b.sync();

    assert!(report.deleted_local.contains(&note_rel(&id)));
    assert!(!note_file(&b.book, &id).exists());
    let trashed: Vec<PathBuf> = std::fs::read_dir(sync_trash_dir(&b.book.root))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(trashed.len(), 1);
    assert!(trashed[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with(&note_rel(&id)));
    assert_eq!(std::fs::read(&trashed[0]).unwrap(), original_bytes);

    // The trash is device-local: a further pass neither syncs it nor resurrects the note.
    assert!(b.sync().is_noop());
    assert!(!a.remote.join("_derived").exists());
}

#[test]
fn editor_save_during_a_pass_is_merged_not_overwritten_by_a_pull() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    let mut remote_edit = a.book.store.read_note(&id).unwrap();
    remote_edit.body = "remote edit".into();
    a.book.save_note(&remote_edit).unwrap();
    a.sync();

    let mid_pass = serialized_with_body(&b.book, &id, "local edit during pass");
    let report = engine_editing_during_list(&b, note_file(&b.book, &id), mid_pass)
        .sync()
        .unwrap();

    assert!(!report.pulled.contains(&note_rel(&id)), "{report:?}");
    // The mid-pass save never saw A's edit, so the two are concurrent: a conflict, not a merge.
    assert!(report.conflicted.contains(&note_rel(&id)), "{report:?}");
    b.book.store.refresh().unwrap();
    // LWW: the mid-pass save is the newest write, so it wins the merge (and was never clobbered)...
    assert_eq!(body_of(&b.book, &id), "local edit during pass");
    // ...and A's concurrent edit survives as a conflict copy instead of being dropped.
    let notes = b.book.store.read_all_notes().unwrap();
    assert!(
        notes
            .iter()
            .any(|note| note.id.ulid() != id.ulid() && note.body == "remote edit"),
        "A's losing edit must be kept"
    );
}

#[test]
fn editor_save_during_a_pass_survives_a_planned_merge() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    let mut remote_edit = a.book.store.read_note(&id).unwrap();
    remote_edit.body = "remote edit".into();
    a.book.save_note(&remote_edit).unwrap();
    a.sync();

    // Changed on both sides before the pass, so the plan says Merge; step 1 reconciles this body
    // into B's sidecar.
    let mut local_edit = b.book.store.read_note(&id).unwrap();
    local_edit.body = "local edit before pass".into();
    b.book.save_note(&local_edit).unwrap();

    let mid_pass = serialized_with_body(&b.book, &id, "local edit during pass");
    let report = engine_editing_during_list(&b, note_file(&b.book, &id), mid_pass)
        .sync()
        .unwrap();

    assert!(!report.pulled.contains(&note_rel(&id)), "{report:?}");
    b.book.store.refresh().unwrap();
    let notes = b.book.store.read_all_notes().unwrap();
    assert!(
        notes
            .iter()
            .any(|note| note.body == "local edit during pass"),
        "the mid-pass save must not be overwritten by the merge: {:?}",
        notes.iter().map(|n| &n.body).collect::<Vec<_>>()
    );
    assert!(
        notes.iter().any(|note| note.body == "remote edit"),
        "A's concurrent edit must be kept"
    );
}

#[test]
fn editor_save_during_a_pass_is_repushed_not_trashed_by_a_remote_delete() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    a.book.delete_note(&id).unwrap();
    a.sync();

    let mid_pass = serialized_with_body(&b.book, &id, "saved while syncing");
    let report = engine_editing_during_list(&b, note_file(&b.book, &id), mid_pass)
        .sync()
        .unwrap();

    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert!(report.pushed.contains(&note_rel(&id)), "{report:?}");
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "saved while syncing");

    // The kept work propagates back to the device that deleted it.
    a.sync();
    a.book.store.refresh().unwrap();
    assert_eq!(body_of(&a.book, &id), "saved while syncing");
}

#[cfg(unix)]
#[test]
fn symlink_cycles_in_book_and_remote_do_not_overflow_the_walk() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "linked", "still syncs");
    std::os::unix::fs::symlink(&a.book.root, a.book.root.join("loop")).unwrap();
    std::os::unix::fs::symlink(&a.remote, a.remote.join("loop")).unwrap();

    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "still syncs");
}

/// Lists one ordinary file plus escaping paths, serving bytes for any of them.
struct EscapingPathRemote;

const ESCAPING_REMOTE_PATHS: &[&str] = &["../escape.txt", "/abs/escape.txt", "a//b.txt", "x/.."];

impl SyncProvider for EscapingPathRemote {
    fn name(&self) -> &str {
        crate::sync::provider::LOCAL_FOLDER_ID
    }
    fn resolved_remote_root(&self) -> String {
        String::new()
    }
    fn list(&self, _request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        Ok(RemoteListing::from_entries(
            ESCAPING_REMOTE_PATHS
                .iter()
                .chain(["ordinary.txt"].iter())
                .map(|path| RemoteEntry {
                    path: (*path).to_string(),
                    revision: "rev".to_string(),
                    remote_fingerprint: fixed_remote_fingerprint(),
                })
                .collect(),
        ))
    }
    fn get(&self, _path: &str) -> CoreResult<Vec<u8>> {
        Ok(b"bytes".to_vec())
    }
    fn current_fingerprint(
        &self,
        _path: &str,
    ) -> CoreResult<Option<crate::sync::provider::RemoteFingerprint>> {
        Ok(None)
    }
    fn put_if_remote_unchanged(
        &self,
        _path: &str,
        _bytes: &[u8],
        _expected: &RemoteExpectation,
    ) -> CoreResult<PutOutcome> {
        Ok(accepted_put("rev"))
    }
    fn delete_if_remote_unchanged(
        &self,
        _path: &str,
        _expected: &RemoteExpectation,
    ) -> CoreResult<DeleteOutcome> {
        Ok(DeleteOutcome::Deleted)
    }
}

#[test]
fn escaping_remote_paths_are_refused_and_reported_not_rewritten() {
    let enclosing = tempfile::tempdir().unwrap();
    let book = Book::create(enclosing.path().join("book"), "Victim").unwrap();
    let cfg = SyncConfig {
        crdt_backend: crate::crdt::LWW_BACKEND.to_string(),
        ..SyncConfig::default()
    };
    let actor = actor_id_for(book.root.as_path()).unwrap();
    let engine = SyncEngine::new(book.root.clone(), Box::new(EscapingPathRemote), actor, &cfg);

    let report = engine.sync().unwrap();

    let mut refused = report.refused_remote_paths.clone();
    refused.sort();
    let mut expected: Vec<String> = ESCAPING_REMOTE_PATHS
        .iter()
        .map(|p| p.to_string())
        .collect();
    expected.sort();
    assert_eq!(refused, expected);
    assert_eq!(report.pulled, vec!["ordinary.txt".to_string()]);
    // Not rewritten to a "nearby" path either: `a//b.txt` must not land as `a/b.txt`.
    assert!(!book.root.join("a").exists());
    assert!(!book.root.join("escape.txt").exists());
    assert!(!enclosing.path().join("escape.txt").exists());
}

#[test]
fn expired_sync_trash_is_purged_with_the_books_deletion_delay() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Trash").unwrap();
    let now = Utc::now();
    let delay = chrono::Duration::days(book.config.cleanup.deletion_delay_days as i64);
    std::fs::write(book.root.join("old.txt"), b"old").unwrap();
    std::fs::write(book.root.join("recent.txt"), b"recent").unwrap();
    let old = move_to_sync_trash(
        &book.root,
        &book.root.join("old.txt"),
        "old.txt",
        now - delay - chrono::Duration::days(1),
    )
    .unwrap();
    let recent =
        move_to_sync_trash(&book.root, &book.root.join("recent.txt"), "recent.txt", now).unwrap();

    crate::app::lifecycle::purge_expired(&book, now).unwrap();

    assert!(!old.exists());
    assert!(recent.exists());
}
