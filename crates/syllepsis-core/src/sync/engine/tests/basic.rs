//! Two-device round trips, no-op passes, embedding sidecars, and concurrent-edit convergence.

use super::*;

#[test]
fn note_created_on_one_device_pulls_to_the_other() {
    let (_tmp, a, b) = two_devices();
    let note = a.book.new_note(ObjectType::Note, "kitchen").unwrap();
    a.book
        .save_note(&{
            let mut n = note.clone();
            n.body = "breaker panel notes".into();
            n
        })
        .unwrap();

    let push = a.sync();
    assert!(push.pushed.iter().any(|p| p.ends_with(".md")));

    let pull = b.sync();
    assert!(pull.pulled.iter().any(|p| p.ends_with(".md")));
    // The note (and its sidecar) arrived on device B.
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &note.id), "breaker panel notes");
    assert!(crate::storage::layout::crdt_sidecar_path(b.book.root.as_path(), &note.id).exists());
}

#[test]
fn second_sync_with_no_changes_is_a_noop() {
    // The core loop-prevention guarantee.
    let (_tmp, a, b) = two_devices();
    let note = a.book.new_note(ObjectType::Note, "n").unwrap();
    let mut n = note.clone();
    n.body = "content".into();
    a.book.save_note(&n).unwrap();

    a.sync();
    b.sync();
    // Everything is now in sync; a second pass on each side must touch nothing.
    assert!(a.sync().is_noop(), "device A re-sync should be a no-op");
    assert!(b.sync().is_noop(), "device B re-sync should be a no-op");
}

#[test]
fn embedding_sidecars_sync_without_entering_the_note_scan() {
    let (_tmp, a, b) = two_devices();
    let mut note = a.book.new_note(ObjectType::Note, "embedded").unwrap();
    note.body = "garden compost".into();
    a.book.save_note(&note).unwrap();
    crate::embeddings::repository::write_test_sidecars(&a.book, &[note.clone()]);

    a.sync();
    b.sync();

    let sidecar = crate::storage::layout::embedding_sidecar_path(&b.book.root, &note.id);
    assert!(sidecar.exists());
    assert!(crate::embeddings::read_sidecar(&sidecar).is_ok());
    b.book.store.refresh().unwrap();
    assert_eq!(b.book.store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn human_readable_remote_shares_embedding_records_but_never_crdt_sidecars() {
    let (_tmp, a, _b) = two_devices();
    let mut note = a.book.new_note(ObjectType::Note, "readable").unwrap();
    note.body = "visible markdown".into();
    a.book.save_note(&note).unwrap();
    crate::embeddings::repository::write_test_sidecars(&a.book, &[note.clone()]);

    let report = a.human_readable_engine().sync().unwrap();

    assert!(report.pushed.iter().any(|path| path.ends_with(".md")));
    assert!(a.remote.join(format!("{}.md", note.id.as_str())).exists());
    assert!(!a.remote.join("_crdt").exists());
    assert!(a
        .remote
        .join(format!("_embeddings/{}.svec", note.id.ulid()))
        .exists());
}

#[test]
fn human_readable_remote_keeps_embedding_records_local_when_sharing_is_off() {
    let (_tmp, a, _b) = two_devices_with(SyncConfig {
        crdt_backend: crate::crdt::LWW_BACKEND.to_string(),
        share_embeddings_via_cloud: false,
        ..SyncConfig::default()
    });
    let mut note = a.book.new_note(ObjectType::Note, "readable").unwrap();
    note.body = "visible markdown".into();
    a.book.save_note(&note).unwrap();
    crate::embeddings::repository::write_test_sidecars(&a.book, &[note.clone()]);

    a.human_readable_engine().sync().unwrap();

    assert!(a.remote.join(format!("{}.md", note.id.as_str())).exists());
    assert!(!a.remote.join("_crdt").exists());
    assert!(!a.remote.join("_embeddings").exists());
}

#[test]
fn several_embedding_conflicts_in_one_pass_still_converge() {
    // Two conflicting embedding sidecars in a single pass now share one lazily-opened `Book`
    // handle instead of one open each. Ranking must be unaffected: both conflicts resolve, the
    // devices converge on the same bytes, and the pass settles.
    let (_tmp, a, b) = two_devices();
    let mut first = a.book.new_note(ObjectType::Note, "first").unwrap();
    first.body = "compost pile".into();
    a.book.save_note(&first).unwrap();
    let mut second = a.book.new_note(ObjectType::Note, "second").unwrap();
    second.body = "seed trays".into();
    a.book.save_note(&second).unwrap();
    crate::embeddings::repository::write_test_sidecars(&a.book, &[first.clone(), second.clone()]);
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    // Each device edits both notes differently and regenerates both sidecars, so all four
    // sidecars differ and both embedding paths conflict in the same pass.
    let regenerate_sidecars = |device: &Device, suffix: &str| {
        let notes: Vec<crate::model::Note> = [&first.id, &second.id]
            .into_iter()
            .map(|id| {
                let mut note = device.book.store.read_note(id).unwrap();
                note.body = format!("{} {suffix}", note.body);
                device.book.save_note(&note).unwrap();
                note
            })
            .collect();
        crate::embeddings::repository::write_test_sidecars(&device.book, &notes);
    };
    regenerate_sidecars(&a, "from A");
    regenerate_sidecars(&b, "from B");
    a.sync();

    let report = b.sync();
    let conflicted_embeddings: Vec<&String> = report
        .conflicted
        .iter()
        .filter(|path| is_embedding_sidecar(path.as_str()))
        .collect();
    assert_eq!(
        conflicted_embeddings.len(),
        2,
        "both embedding sidecars conflict in one pass: {report:?}"
    );

    // Both replicas end up with identical sidecar bytes for both notes, and sync settles.
    for _ in 0..3 {
        a.sync();
        b.sync();
    }
    for id in [&first.id, &second.id] {
        let on_a = std::fs::read(crate::storage::layout::embedding_sidecar_path(
            &a.book.root,
            id,
        ))
        .unwrap();
        let on_b = std::fs::read(crate::storage::layout::embedding_sidecar_path(
            &b.book.root,
            id,
        ))
        .unwrap();
        assert_eq!(on_a, on_b, "embedding sidecars must converge");
        assert!(crate::embeddings::sidecar::decode(&on_a).is_ok());
    }
    assert!(a.sync().is_noop() && b.sync().is_noop(), "must settle");
}

#[test]
fn os_metadata_files_are_not_synced() {
    let (_tmp, a, _b) = two_devices();
    std::fs::write(a.book.root.join(".DS_Store"), b"finder").unwrap();
    std::fs::create_dir_all(a.book.root.join("_categories")).unwrap();
    std::fs::write(a.book.root.join("_categories/.DS_Store"), b"finder").unwrap();

    let report = a.sync();

    assert!(!report.pushed.iter().any(|path| path.contains(".DS_Store")));
    assert!(!a.remote.join(".DS_Store").exists());
    assert!(!a.remote.join("_categories/.DS_Store").exists());
}

#[test]
fn concurrent_note_edits_converge() {
    let (_tmp, a, b) = two_devices();
    let note = a.book.new_note(ObjectType::Note, "shared").unwrap();
    let mut base = note.clone();
    base.body = "base".into();
    a.book.save_note(&base).unwrap();
    a.sync();
    b.sync();
    b.book.store.refresh().unwrap();

    // Both devices edit the same note's body before the next sync.
    let mut ea = a.book.store.read_note(&note.id).unwrap();
    ea.body = "edit from A".into();
    a.book.save_note(&ea).unwrap();
    let mut eb = b.book.store.read_note(&note.id).unwrap();
    eb.body = "edit from B".into();
    b.book.save_note(&eb).unwrap();

    // Sync both ways until quiescent; replicas must converge to the same body.
    for _ in 0..3 {
        a.sync();
        b.sync();
    }
    a.book.store.refresh().unwrap();
    b.book.store.refresh().unwrap();
    let final_a = body_of(&a.book, &note.id);
    let final_b = body_of(&b.book, &note.id);
    assert_eq!(final_a, final_b, "replicas must converge");
    assert!(
        final_a == "edit from A" || final_a == "edit from B",
        "LWW keeps one of the two concurrent edits, got {final_a:?}"
    );
    assert!(a.sync().is_noop() && b.sync().is_noop(), "must settle");
}

#[test]
fn concurrent_category_edits_produce_a_conflict_copy() {
    let (_tmp, a, b) = two_devices();
    // A non-note file (a category) edited on both devices is not CRDT-mergeable.
    crate::app::commands::create_category(&a.book, crate::model::Category::new("electrical"))
        .unwrap();
    a.sync();
    b.sync();

    let mut cat_a = crate::model::Category::new("electrical");
    cat_a.long_name = "From A".into();
    crate::app::commands::create_category(&a.book, cat_a).unwrap();
    let mut cat_b = crate::model::Category::new("electrical");
    cat_b.long_name = "From B".into();
    crate::app::commands::create_category(&b.book, cat_b).unwrap();

    for _ in 0..3 {
        a.sync();
        b.sync();
    }
    // A deterministic conflict copy of the category exists on both devices and they converge.
    let has_conflict = |root: &Path| {
        std::fs::read_dir(root.join("_categories"))
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains("conflict"))
    };
    assert!(has_conflict(a.book.root.as_path()));
    assert!(has_conflict(b.book.root.as_path()));
    assert!(a.sync().is_noop() && b.sync().is_noop());
}
