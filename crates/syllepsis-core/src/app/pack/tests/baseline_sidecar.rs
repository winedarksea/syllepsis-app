//! Baseline capture must extend the live CRDT sidecar, never replace it, and a body that ends in a
//! newline must still match its baseline after the note round-trips through disk.

use super::*;

#[test]
fn pack_body_with_a_trailing_newline_still_matches_its_baseline() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "Intro\n", &["garden"]);
    let pack = build_pack(&source, &spec()).unwrap();
    assert_eq!(
        pack.notes[0].body, "Intro\n",
        "fixture must keep the newline"
    );

    let (_d2, target) = book();
    import_pack(&target, &pack, &selected_options(&note_id)).unwrap();

    assert_eq!(get_note(&target, &note_id).unwrap().body, "Intro\n");
    assert_eq!(
        note_import_status(&target, "garden-pack", &note_id).unwrap(),
        ImportStatus::Update
    );
}

#[cfg(feature = "loro")]
fn edit_through_the_editor(book: &Book, note_id: &str, body: &str) {
    let mut dto = get_note(book, note_id).unwrap();
    dto.baseline_body = Some(dto.body.clone());
    dto.body = body.into();
    update_note(book, dto).unwrap();
}

#[cfg(feature = "loro")]
fn sidecar_bytes(book: &Book, note_id: &str) -> Vec<u8> {
    let id = NoteId::parse(note_id).unwrap();
    std::fs::read(crate::storage::layout::crdt_sidecar_path(&book.root, &id)).unwrap()
}

/// Device A's sidecar was already synced to device B. After A overwrites the note from a pack and
/// keeps typing, B merging A's sidecar must end up with A's text: a text-rebuilt sidecar would make
/// A reuse op ids that B already holds, and B would drop A's new edits.
#[cfg(feature = "loro")]
#[test]
fn overwrite_keeps_device_history_so_later_edits_still_sync() {
    let fixture = version_update_fixture();
    let device_a = &fixture.target;
    edit_through_the_editor(device_a, &fixture.note_id, "v1 body\nmy local line");
    let synced_to_device_b = sidecar_bytes(device_a, &fixture.note_id);

    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Overwrite,
    );
    let report = import_pack(device_a, &fixture.pack_v2, &options).unwrap();
    assert_eq!(report.overwritten, vec![fixture.note_id.clone()]);
    edit_through_the_editor(
        device_a,
        &fixture.note_id,
        "v1.1 body\ntyped after overwrite",
    );
    let device_a_text = get_note(device_a, &fixture.note_id).unwrap().body;

    let backend = crate::crdt::select_crdt_backend(&device_a.config.sync);
    assert_eq!(backend.name(), crate::crdt::LORO_BACKEND);
    let mut device_b = backend
        .load_document(&crate::crdt::ActorId::new("device-b"), &synced_to_device_b)
        .unwrap();
    device_b
        .merge(&sidecar_bytes(device_a, &fixture.note_id))
        .unwrap();
    assert_eq!(device_b.text(), device_a_text);
}

/// Op-id peers recorded in a Loro sidecar (the keys of its version vector).
#[cfg(feature = "loro")]
fn sidecar_peers(book: &Book, note_id: &str) -> std::collections::BTreeSet<String> {
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let doc = backend
        .load_document(
            &crate::crdt::ActorId::new("reader"),
            &sidecar_bytes(book, note_id),
        )
        .unwrap();
    let version_vector: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&doc.version_vector_json().unwrap()).unwrap();
    version_vector.into_keys().collect()
}

/// A pack import with no local sidecar starts the live sidecar from the shared baseline seed. If
/// the sidecar is lost and the pack imported again, the device's edits on top must not reuse the
/// op ids its first-import edits (already on device B) used, or B tears or drops them.
#[cfg(feature = "loro")]
#[test]
fn reimport_after_a_lost_sidecar_does_not_reuse_device_op_ids() {
    let fixture = version_update_fixture();
    let device_a = &fixture.target;
    edit_through_the_editor(device_a, &fixture.note_id, "v1 body\nfirst local line");
    let synced_to_device_b = sidecar_bytes(device_a, &fixture.note_id);
    let peers_before_loss = sidecar_peers(device_a, &fixture.note_id);

    let id = NoteId::parse(&fixture.note_id).unwrap();
    std::fs::remove_file(crate::storage::layout::crdt_sidecar_path(
        &device_a.root,
        &id,
    ))
    .unwrap();
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Overwrite,
    );
    import_pack(device_a, &fixture.pack_v2, &options).unwrap();
    edit_through_the_editor(device_a, &fixture.note_id, "v1.1 body\nsecond local line");

    let peers_after_loss = sidecar_peers(device_a, &fixture.note_id);
    assert!(
        peers_before_loss.is_disjoint(&peers_after_loss),
        "reused peers: {peers_before_loss:?} vs {peers_after_loss:?}"
    );
    let backend = crate::crdt::select_crdt_backend(&device_a.config.sync);
    let mut device_b = backend
        .load_document(&crate::crdt::ActorId::new("device-b"), &synced_to_device_b)
        .unwrap();
    let mut device_a_doc = backend
        .load_document(
            &crate::sync::actor_id_for(&device_a.root).unwrap(),
            &sidecar_bytes(device_a, &fixture.note_id),
        )
        .unwrap();
    device_b.merge(&device_a_doc.snapshot().unwrap()).unwrap();
    device_a_doc.merge(&synced_to_device_b).unwrap();
    let merged = device_b.text();
    assert_eq!(merged, device_a_doc.text(), "replicas diverged");
    // The two histories are unrelated (the sidecar was lost), so both texts survive whole.
    assert!(merged.contains("v1 body\nfirst local line"), "{merged:?}");
    assert!(
        merged.contains("v1.1 body\nsecond local line"),
        "{merged:?}"
    );
}

/// A second pack Merge must still be a real 3-way merge: the live sidecar has to descend from the
/// baseline the first import recorded, or the merge duplicates the shared text.
#[cfg(feature = "loro")]
#[test]
fn merge_after_local_edits_does_not_duplicate_shared_text() {
    let fixture = version_update_fixture();
    edit_through_the_editor(&fixture.target, &fixture.note_id, "v1 body\nlocal addition");
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Merge,
    );

    import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    let merged_body = get_note(&fixture.target, &fixture.note_id).unwrap().body;
    assert_eq!(
        merged_body.matches("v1.1 body").count(),
        1,
        "{merged_body:?}"
    );
    assert_eq!(merged_body.matches("local addition").count(), 1);
    assert!(!merged_body.contains("v1 body\n"), "{merged_body:?}");
}

/// Merge is a 3-way merge through the baseline's history: a live sidecar that was reseeded
/// (unrelated) or lost since the import would make it duplicate text, so it is not offered, and
/// a Merge requested anyway leaves the note untouched.
#[cfg(feature = "loro")]
#[test]
fn merge_is_not_offered_when_the_sidecar_is_unrelated_or_missing() {
    let fixture = version_update_fixture();
    edit_through_the_editor(&fixture.target, &fixture.note_id, "v1 body\nlocal addition");
    let id = NoteId::parse(&fixture.note_id).unwrap();
    let sidecar = crate::storage::layout::crdt_sidecar_path(&fixture.target.root, &id);
    let offered = |book: &Book| {
        preview_import(book, &fixture.pack_v2).unwrap().notes[0]
            .available_resolutions
            .contains(&NoteResolution::Merge)
    };
    assert!(
        offered(&fixture.target),
        "positive control: related sidecar"
    );

    let backend = crate::crdt::select_crdt_backend(&fixture.target.config.sync);
    let actor = crate::sync::actor_id_for(&fixture.target.root).unwrap();
    let local_body = get_note(&fixture.target, &fixture.note_id).unwrap().body;
    let unrelated = backend
        .new_document(&actor, &local_body)
        .snapshot()
        .unwrap();
    std::fs::write(&sidecar, unrelated).unwrap();
    assert!(!offered(&fixture.target), "unrelated sidecar");
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Merge,
    );
    let _ = import_pack(&fixture.target, &fixture.pack_v2, &options);
    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        local_body,
        "a refused Merge must not change the note"
    );

    std::fs::remove_file(&sidecar).unwrap();
    assert!(!offered(&fixture.target), "missing sidecar");
}

/// An empty pack body seeds a baseline with no ops, which every history trivially "contains".
/// Treating that as shared ancestry would let Merge splice the pack text into an unrelated live
/// sidecar, so Merge is neither offered nor applied.
#[cfg(feature = "loro")]
#[test]
fn merge_is_not_offered_from_an_empty_pack_body_baseline() {
    let fixture = version_update_fixture_with_v1_body("");
    let id = NoteId::parse(&fixture.note_id).unwrap();
    let sidecar = crate::storage::layout::crdt_sidecar_path(&fixture.target.root, &id);
    edit_through_the_editor(&fixture.target, &fixture.note_id, "local text");
    let backend = crate::crdt::select_crdt_backend(&fixture.target.config.sync);
    let actor = crate::sync::actor_id_for(&fixture.target.root).unwrap();
    let unrelated = backend
        .new_document(&actor, "local text")
        .snapshot()
        .unwrap();
    std::fs::write(&sidecar, unrelated).unwrap();

    let preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert!(
        !preview.notes[0]
            .available_resolutions
            .contains(&NoteResolution::Merge),
        "{:?}",
        preview.notes[0].available_resolutions
    );
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Merge,
    );
    let _ = import_pack(&fixture.target, &fixture.pack_v2, &options);
    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        "local text",
        "a refused Merge must not change the note"
    );
}
