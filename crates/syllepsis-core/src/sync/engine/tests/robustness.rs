//! Loro merges, external edits, corrupted notes/sidecars, and hostile remote paths.

use super::*;

#[cfg(feature = "loro")]
#[test]
fn loro_backend_merges_both_concurrent_edits_through_the_engine() {
    // With the fine-grained backend, the engine should keep *both* devices' edits — the
    // advantage over the LWW default, verified end-to-end through the sync pipeline.
    let cfg = SyncConfig {
        crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
        ..SyncConfig::default()
    };
    let (_tmp, a, b) = two_devices_with(cfg);
    let note = a.book.new_note(ObjectType::Note, "shared").unwrap();
    let mut base = note.clone();
    base.body = "base.".into();
    a.book.save_note(&base).unwrap();
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    let mut ea = a.book.store.read_note(&note.id).unwrap();
    ea.body = "base. APPEND-A".into();
    a.book.save_note(&ea).unwrap();
    let mut eb = b.book.store.read_note(&note.id).unwrap();
    eb.body = "PREPEND-B base.".into();
    b.book.save_note(&eb).unwrap();

    for _ in 0..4 {
        a.sync();
        b.sync();
    }
    a.book.store.refresh().unwrap();
    b.book.store.refresh().unwrap();
    let final_a = body_of(&a.book, &note.id);
    assert_eq!(final_a, body_of(&b.book, &note.id), "replicas converge");
    assert!(final_a.contains("APPEND-A"), "kept A's edit: {final_a:?}");
    assert!(final_a.contains("PREPEND-B"), "kept B's edit: {final_a:?}");
}

#[test]
fn external_markdown_edit_is_ingested_into_the_sidecar() {
    let (_tmp, a, _b) = two_devices();
    let note = a.book.new_note(ObjectType::Note, "ext").unwrap();
    let mut n = note.clone();
    n.body = "original".into();
    a.book.save_note(&n).unwrap();
    a.sync();

    // Edit the markdown file directly (as an external tool would), then sync.
    let note_path = a
        .book
        .root
        .join(crate::storage::layout::note_filename(&note.id));
    let raw = std::fs::read_to_string(&note_path).unwrap();
    std::fs::write(&note_path, raw.replace("original", "edited externally")).unwrap();
    a.book.store.refresh().unwrap();
    a.sync();

    // The sidecar now reflects the external edit (reconcile folded markdown → CRDT).
    let sidecar = crate::storage::layout::crdt_sidecar_path(a.book.root.as_path(), &note.id);
    let backend = crate::crdt::select_crdt_backend(&a.cfg);
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let doc = backend
        .load_document(&actor, &std::fs::read(&sidecar).unwrap())
        .unwrap();
    assert_eq!(doc.text(), "edited externally");
}

#[test]
fn sync_survives_a_corrupted_local_note_without_deleting_it_remotely() {
    let (_tmp, a, b) = two_devices();
    let note = add_note(&a, "n", "hello");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &note), "hello");

    // Hand-corrupt A's local copy directly on disk (bad YAML), bypassing the store.
    let note_path = a
        .book
        .root
        .join(crate::storage::layout::note_filename(&note));
    std::fs::write(&note_path, "---\nid: [ not valid\n---\nhello").unwrap();
    a.book.store.refresh().unwrap();

    // The pass must not error out, must record the file as skipped-unparseable (not silently
    // dropped), and must never treat it as deleted.
    let report = a.engine().sync().unwrap();
    assert!(report
        .skipped_unparseable
        .iter()
        .any(|p| p.ends_with(&crate::storage::layout::note_filename(&note))));
    assert!(report.deleted_remote.is_empty());

    // The remote still has a copy of the file (never deleted out from under B).
    let remote_path = a.remote.join(crate::storage::layout::note_filename(&note));
    assert!(remote_path.exists());

    // B can still sync without error too.
    assert!(b.engine().sync().is_ok());
}

#[test]
fn merge_falls_back_to_conflict_when_the_local_note_is_unparseable() {
    let (_tmp, a, b) = two_devices();
    let note = add_note(&a, "n", "base");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    // B changes the note normally so the plan will want to Merge on the next pass...
    let mut eb = b.book.store.read_note(&note).unwrap();
    eb.body = "edit from B".into();
    b.book.save_note(&eb).unwrap();
    b.sync();

    // ...but A's local copy is corrupt, so there's no reliable body to merge against.
    let note_path = a
        .book
        .root
        .join(crate::storage::layout::note_filename(&note));
    std::fs::write(&note_path, "---\nid: [ not valid\n---\nhello").unwrap();
    a.book.store.refresh().unwrap();

    let report = a.engine().sync().unwrap();
    assert!(report.conflicted.iter().any(|p| p.ends_with(".md")));
    assert!(report.merged.is_empty());

    // A conflict copy preserving A's corrupt bytes exists alongside the winner.
    let has_conflict = std::fs::read_dir(a.book.root.as_path())
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().contains("conflict"));
    assert!(has_conflict);
}

#[test]
fn merge_falls_back_to_conflict_on_invalid_utf8_remote_note() {
    let (_tmp, a, b) = two_devices();
    let note = add_note(&a, "n", "hello");
    a.sync();
    b.sync();

    // A edits locally so the plan wants to Merge this note on the next pass.
    let mut ea = a.book.store.read_note(&note).unwrap();
    ea.body = "edit from A".into();
    a.book.save_note(&ea).unwrap();
    let local_bytes_before_conflict = std::fs::read(
        a.book
            .root
            .join(crate::storage::layout::note_filename(&note)),
    )
    .unwrap();

    // Directly corrupt the remote copy with invalid UTF-8 bytes and drop its sidecar, as if
    // an external tool wrote garbage with no CRDT record for it.
    let remote_note_path = a.remote.join(crate::storage::layout::note_filename(&note));
    let corrupt_remote_bytes = vec![b'h', b'i', 0xff, 0xfe];
    std::fs::write(&remote_note_path, &corrupt_remote_bytes).unwrap();
    std::fs::remove_file(crate::storage::layout::crdt_sidecar_path(&a.remote, &note)).unwrap();

    let report = a.engine().sync().unwrap();
    assert!(report.conflicted.iter().any(|p| p.ends_with(".md")));
    assert!(report.merged.is_empty());

    // Whichever variant "won" the byte-level conflict, it must be exactly one of the two
    // original byte sequences verbatim — never a synthesized `U+FFFD`-laden merge product.
    let local_now = std::fs::read(
        a.book
            .root
            .join(crate::storage::layout::note_filename(&note)),
    )
    .unwrap();
    assert!(
        local_now == local_bytes_before_conflict || local_now == corrupt_remote_bytes,
        "conflict resolution must preserve one variant byte-for-byte"
    );
}

#[test]
fn corrupt_local_sidecar_is_rebuilt_from_markdown() {
    let (_tmp, a, _b) = two_devices();
    let note = add_note(&a, "n", "hello");
    a.sync(); // creates a good sidecar

    // Corrupt the sidecar directly on disk, with no remote copy to adopt instead.
    let sidecar = crate::storage::layout::crdt_sidecar_path(a.book.root.as_path(), &note);
    std::fs::write(&sidecar, b"not a valid crdt snapshot").unwrap();
    let note_rel = crate::storage::layout::note_filename(&note);
    std::fs::remove_file(a.remote.join(sidecar_rel_path(&note_rel).unwrap())).unwrap();

    let report = a.engine().sync().unwrap();
    assert!(report.rebuilt_sidecars.iter().any(|p| p.ends_with(".md")));

    // The note body itself is untouched by the rebuild.
    assert_eq!(body_of(&a.book, &note), "hello");
    // The sidecar is valid again and reflects the current body.
    let backend = crate::crdt::select_crdt_backend(&a.cfg);
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let doc = backend
        .load_document(&actor, &std::fs::read(&sidecar).unwrap())
        .unwrap();
    assert_eq!(doc.text(), "hello");
}

#[test]
fn corrupt_local_sidecar_adopts_the_trusted_remote_copy() {
    let (_tmp, a, _b) = two_devices();
    let note = add_note(&a, "n", "hello");
    a.sync();
    let sidecar = crate::storage::layout::crdt_sidecar_path(a.book.root.as_path(), &note);
    let synced_sidecar = std::fs::read(&sidecar).unwrap();
    std::fs::write(&sidecar, b"not a valid crdt snapshot").unwrap();

    let report = a.engine().sync().unwrap();

    assert!(
        report.rebuilt_sidecars.is_empty(),
        "{:?}",
        report.rebuilt_sidecars
    );
    assert_eq!(body_of(&a.book, &note), "hello");
    let backend = crate::crdt::select_crdt_backend(&a.cfg);
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let adopted = backend
        .load_document(&actor, &std::fs::read(&sidecar).unwrap())
        .unwrap();
    assert_eq!(adopted.text(), "hello");
    assert!(adopted.shares_history_with(&synced_sidecar).unwrap());
}

#[cfg(feature = "loro")]
#[test]
fn loro_merge_survives_a_corrupted_local_sidecar() {
    // A corrupt local sidecar (rebuilt fresh from markdown, losing local CRDT history) merging
    // against a remote replica with real history must still converge without error or data
    // loss — the whole point of never propagating the load error out of the sync pass.
    let cfg = SyncConfig {
        crdt_backend: crate::crdt::LORO_BACKEND.to_string(),
        ..SyncConfig::default()
    };
    let (_tmp, a, b) = two_devices_with(cfg);
    let note = add_note(&a, "shared", "base.");
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    let mut eb = b.book.store.read_note(&note).unwrap();
    eb.body = "PREPEND-B base.".into();
    b.book.save_note(&eb).unwrap();
    b.sync();

    // A also edits locally, then its sidecar is corrupted before the merge runs.
    let mut ea = a.book.store.read_note(&note).unwrap();
    ea.body = "base. APPEND-A".into();
    a.book.save_note(&ea).unwrap();
    let sidecar = crate::storage::layout::crdt_sidecar_path(a.book.root.as_path(), &note);
    std::fs::write(&sidecar, b"not a valid crdt snapshot").unwrap();

    for _ in 0..4 {
        assert!(a.engine().sync().is_ok());
        assert!(b.engine().sync().is_ok());
    }
    a.book.store.refresh().unwrap();
    b.book.store.refresh().unwrap();
    let final_a = body_of(&a.book, &note);
    assert_eq!(
        final_a,
        body_of(&b.book, &note),
        "replicas must still converge"
    );
    assert!(!final_a.is_empty(), "no data was lost outright");
}

/// Paths a hostile remote index could advertise to try to write outside the book root.
const TRAVERSING_REMOTE_PATHS: &[&str] = &[
    "../stolen.md",
    "../../stolen.md",
    "/etc/syllepsis-pwned.md",
    "../evil/nested.md",
    "note-x/../../out.md",
];

/// A remote that advertises path-traversing entries and serves bytes for any of them — the
/// hostile-remote case (a compromised cloud folder or a tampered cloud index).
struct TraversingRemote;

impl SyncProvider for TraversingRemote {
    fn name(&self) -> &str {
        crate::sync::provider::LOCAL_FOLDER_ID
    }
    fn resolved_remote_root(&self) -> String {
        String::new()
    }
    fn list(&self, _request: &RemoteListingRequest) -> CoreResult<RemoteListing> {
        Ok(RemoteListing::from_entries(
            TRAVERSING_REMOTE_PATHS
                .iter()
                .map(|path| RemoteEntry {
                    path: (*path).to_string(),
                    revision: "hostile-rev-1".to_string(),
                    remote_fingerprint: fixed_remote_fingerprint(),
                })
                .collect(),
        ))
    }
    fn get(&self, _path: &str) -> CoreResult<Vec<u8>> {
        Ok(b"pwned!!!".to_vec())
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
        Ok(accepted_put("hostile-rev-1"))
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
fn hostile_remote_paths_are_contained_within_the_book_root() {
    let enclosing = tempfile::tempdir().unwrap();
    let book = Book::create(enclosing.path().join("book"), "Victim").unwrap();
    let cfg = SyncConfig {
        crdt_backend: crate::crdt::LWW_BACKEND.to_string(),
        ..SyncConfig::default()
    };
    let actor = actor_id_for(book.root.as_path()).unwrap();
    let engine = SyncEngine::new(book.root.clone(), Box::new(TraversingRemote), actor, &cfg);

    engine.sync().unwrap();

    // The only thing beside the book root is the book itself: every `..`/absolute segment was
    // dropped, so the pulled bytes landed inside the book (or nowhere) — never above it.
    let mut siblings: Vec<String> = std::fs::read_dir(enclosing.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    siblings.sort();
    assert_eq!(siblings, vec!["book".to_string()]);
    assert!(!enclosing.path().join("stolen.md").exists());

    // Path resolution itself is contained, including degenerate rels that reduce to nothing
    // (those land *on* the book root, where the write fails harmlessly rather than escaping).
    for path in TRAVERSING_REMOTE_PATHS
        .iter()
        .chain([".", "..", "../..", "/", ""].iter())
    {
        let resolved = engine.full(path);
        assert!(
            resolved.starts_with(&book.root),
            "{path:?} resolved to {resolved:?}, outside the book root"
        );
    }
}
