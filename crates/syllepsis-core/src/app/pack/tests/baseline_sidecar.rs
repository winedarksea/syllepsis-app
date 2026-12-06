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
