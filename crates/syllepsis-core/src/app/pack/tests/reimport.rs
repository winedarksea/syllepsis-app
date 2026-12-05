//! Re-importing a newer pack version: previews, resolutions, baselines, and local-edit protection.

use super::*;

#[test]
fn preview_marks_v1_import_as_update_and_local_edit_as_locally_modified() {
    let fixture = version_update_fixture();

    let unchanged_preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert_eq!(unchanged_preview.notes[0].status, ImportStatus::Update);

    edit_local_body(
        &fixture.target,
        &fixture.note_id,
        "local compost observations",
    );
    let edited_preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert_eq!(
        edited_preview.notes[0].status,
        ImportStatus::LocallyModified
    );
}

#[test]
fn reimport_default_skip_preserves_local_note_and_baseline() {
    let fixture = version_update_fixture();
    edit_local_body(
        &fixture.target,
        &fixture.note_id,
        "my retained local compost notes",
    );
    let original_manifest = pack_manifest(&fixture.target);
    let original_baseline = original_manifest
        .notes
        .get(&fixture.note_id)
        .cloned()
        .unwrap();

    let report = import_pack(&fixture.target, &fixture.pack_v2, &fixture.base_options).unwrap();

    assert_eq!(
        report.skipped_locally_modified,
        vec![fixture.note_id.clone()]
    );
    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        "my retained local compost notes"
    );
    let manifest = pack_manifest(&fixture.target);
    assert_eq!(manifest.version, "1.0.0");
    assert_eq!(
        manifest.notes.get(&fixture.note_id),
        Some(&original_baseline)
    );
}

#[test]
fn reimport_overwrite_replaces_body_and_advances_baseline() {
    let fixture = version_update_fixture();
    edit_local_body(&fixture.target, &fixture.note_id, "local edit");
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Overwrite,
    );

    let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert_eq!(report.overwritten, vec![fixture.note_id.clone()]);
    let updated = get_note(&fixture.target, &fixture.note_id).unwrap();
    assert_eq!(updated.title, "Compost Updated");
    assert_eq!(updated.summary, "v1.1 summary");
    assert_eq!(updated.body, "v1.1 body");
    assert_eq!(updated.categories, vec!["garden".to_string()]);
    assert_eq!(
        updated.metadata.packs.pack_version.as_deref(),
        Some("1.1.0")
    );
    assert!(!updated.metadata.packs.locally_modified);

    let manifest = pack_manifest(&fixture.target);
    assert_eq!(manifest.version, "1.1.0");
    let baseline = manifest.notes.get(&fixture.note_id).unwrap();
    assert_eq!(baseline.pack_version, "1.1.0");
    let stored = fixture
        .target
        .store
        .read_note(&NoteId::parse(&fixture.note_id).unwrap())
        .unwrap();
    assert_eq!(
        baseline.base_tracked_content_sha256,
        super::super::classify::PackTrackedContent::of_note(&stored).sha256_hex()
    );
}

#[test]
fn reimport_commentary_creates_proposal_without_touching_note() {
    let fixture = version_update_fixture();
    edit_local_body(&fixture.target, &fixture.note_id, "my local body");
    let original_manifest = pack_manifest(&fixture.target);
    let original_baseline = original_manifest
        .notes
        .get(&fixture.note_id)
        .cloned()
        .unwrap();
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Commentary,
    );

    let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert_eq!(report.commentary_created, vec![fixture.note_id.clone()]);
    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        "my local body"
    );
    let commentary = fixture.target.read_all_commentary_notes().unwrap();
    assert!(commentary.iter().any(|note| {
        note.body == "v1.1 body"
            && note
                .commentary
                .as_ref()
                .map(|metadata| metadata.kind == CommentaryKind::Proposal)
                .unwrap_or(false)
    }));
    let manifest = pack_manifest(&fixture.target);
    assert_eq!(manifest.version, "1.0.0");
    assert_eq!(
        manifest.notes.get(&fixture.note_id),
        Some(&original_baseline)
    );
}

#[test]
fn reimport_duplicate_keeps_original_as_user_fork_and_tracks_new_pack_note() {
    let fixture = version_update_fixture();
    edit_local_body(&fixture.target, &fixture.note_id, "my fork");
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Duplicate,
    );

    let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert_eq!(report.duplicated, vec![fixture.note_id.clone()]);
    let original = get_note(&fixture.target, &fixture.note_id).unwrap();
    assert_eq!(original.body, "my fork");
    assert!(!original
        .metadata
        .packs
        .packs
        .contains(&"garden-pack".to_string()));
    assert_eq!(original.metadata.packs.pack_version, None);

    let all_notes = fixture.target.store.read_all_notes().unwrap();
    let duplicate = all_notes
        .iter()
        .find(|note| note.body == "v1.1 body")
        .expect("duplicate note should carry the incoming pack body");
    assert_ne!(duplicate.id.to_string(), fixture.note_id);
    assert!(duplicate
        .metadata
        .packs
        .packs
        .contains(&"garden-pack".to_string()));
    assert_eq!(
        duplicate.metadata.packs.pack_version.as_deref(),
        Some("1.1.0")
    );

    let manifest = pack_manifest(&fixture.target);
    assert!(!manifest.notes.contains_key(&fixture.note_id));
    assert!(manifest.notes.contains_key(&duplicate.id.to_string()));
}

#[test]
#[cfg(not(feature = "loro"))]
fn reimport_merge_without_loro_is_not_offered_and_is_skipped_not_overwritten() {
    let fixture = version_update_fixture();
    edit_local_body(&fixture.target, &fixture.note_id, "local edit");
    let preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert!(!preview.notes[0]
        .available_resolutions
        .contains(&NoteResolution::Merge));
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Merge,
    );

    let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert!(report.merged.is_empty());
    assert_eq!(
        report.skipped_merge_unavailable,
        vec![fixture.note_id.clone()]
    );
    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        "local edit"
    );
    assert_eq!(pack_manifest(&fixture.target).version, "1.0.0");
}

#[cfg(feature = "loro")]
#[test]
fn reimport_merge_resolution_loro_three_way_merges_local_and_pack_edits() {
    let fixture = version_update_fixture();

    edit_local_body(&fixture.target, &fixture.note_id, "v1 body\nlocal addition");
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Merge,
    );

    let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert_eq!(report.merged, vec![fixture.note_id.clone()]);
    let merged_body = get_note(&fixture.target, &fixture.note_id).unwrap().body;
    assert!(merged_body.contains("v1.1 body"));
    assert!(merged_body.contains("local addition"));
}

#[test]
fn reimport_overwrites_unmodified_but_protects_local_edits() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "v1 body", &["garden"]);
    let pack_v1 = build_pack(&source, &spec()).unwrap();

    // Import v1 into the target.
    let (_d2, target) = book();
    let options = ImportOptions {
        selected_note_ids: vec![note_id.clone()],
        category_map: BTreeMap::new(),
        resolutions: BTreeMap::new(),
    };
    import_pack(&target, &pack_v1, &options).unwrap();

    // The user edits the imported note locally.
    let mut edited = get_note(&target, &note_id).unwrap();
    assert!(edited
        .metadata
        .packs
        .packs
        .contains(&"garden-pack".to_string()));
    edited.body = "user's own careful notes".into();
    update_note(&target, edited).unwrap();
    // The note is locally modified (hash differs from baseline).
    let status = note_import_status(&target, "garden-pack", &note_id).unwrap();
    assert_eq!(status, ImportStatus::LocallyModified);
    // Author ships v2 with new content for the same note.
    let mut v2_note = source
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    v2_note.body = "v2 body".into();
    source.save_note(&v2_note).unwrap();
    let mut v2_spec = spec();
    v2_spec.version = "2.0.0".into();
    let pack_v2 = build_pack(&source, &v2_spec).unwrap();

    // Re-import with default resolution (Skip) — locally-modified note is protected.
    let report = import_pack(&target, &pack_v2, &options).unwrap();
    assert_eq!(report.skipped_locally_modified, vec![note_id.clone()]);
    assert_eq!(
        get_note(&target, &note_id).unwrap().body,
        "user's own careful notes"
    );
}

#[test]
fn missing_manifest_defaults_existing_pack_note_to_locally_modified() {
    // `_packs/` is device-local and never synced, so a second device importing this book has
    // no manifest baseline even though the note carries `garden-pack` membership in its
    // frontmatter (which *does* sync). The fallback must not trust the eager flag alone.
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "v1 body", &["garden"]);
    let pack_v1 = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    let options = selected_options(&note_id);
    import_pack(&target, &pack_v1, &options).unwrap();
    edit_local_body(&target, &note_id, "user's own careful notes");

    // Simulate a second device: the manifest never made it here.
    std::fs::remove_file(
        crate::storage::layout::pack_manifest_path(&target.root, "garden-pack").unwrap(),
    )
    .unwrap();

    let status = note_import_status(&target, "garden-pack", &note_id).unwrap();
    assert_eq!(status, ImportStatus::LocallyModified);

    // The edit survives a re-import with the default (Skip) resolution.
    let mut v2_spec = spec();
    v2_spec.version = "2.0.0".into();
    let pack_v2 = build_pack(&source, &v2_spec).unwrap();
    let report = import_pack(&target, &pack_v2, &options).unwrap();
    assert_eq!(report.skipped_locally_modified, vec![note_id.clone()]);
    assert_eq!(
        get_note(&target, &note_id).unwrap().body,
        "user's own careful notes"
    );
}

#[test]
fn corrupt_manifest_is_treated_as_missing_not_fatal() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "v1 body", &["garden"]);
    let pack_v1 = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    let options = selected_options(&note_id);
    import_pack(&target, &pack_v1, &options).unwrap();

    let manifest_path =
        crate::storage::layout::pack_manifest_path(&target.root, "garden-pack").unwrap();
    std::fs::write(&manifest_path, b"{ not valid json").unwrap();

    // Loading degrades to a fresh/default manifest instead of erroring...
    let manifest = BookPackManifest::load(&target.root, "garden-pack").unwrap();
    assert!(manifest.notes.is_empty());

    // ...and a preview/import against the corrupt manifest doesn't hard-fail.
    assert!(preview_import(&target, &pack_v1).is_ok());
}

#[test]
fn reimport_with_overwrite_resolution_replaces_local_edit() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "v1 body", &["garden"]);
    let pack_v1 = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    let base_options = ImportOptions {
        selected_note_ids: vec![note_id.clone()],
        category_map: BTreeMap::new(),
        resolutions: BTreeMap::new(),
    };
    import_pack(&target, &pack_v1, &base_options).unwrap();

    // User edits the note.
    let mut edited = get_note(&target, &note_id).unwrap();
    edited.body = "local edit".into();
    update_note(&target, edited).unwrap();

    // Re-import v2 with Overwrite resolution.
    let mut v2_note = source
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    v2_note.body = "v2 body".into();
    source.save_note(&v2_note).unwrap();
    let mut v2_spec = spec();
    v2_spec.version = "2.0.0".into();
    let pack_v2 = build_pack(&source, &v2_spec).unwrap();

    let mut overwrite_options = base_options.clone();
    overwrite_options
        .resolutions
        .insert(note_id.clone(), NoteResolution::Overwrite);
    let report = import_pack(&target, &pack_v2, &overwrite_options).unwrap();
    assert!(report.overwritten.contains(&note_id));
    assert_eq!(get_note(&target, &note_id).unwrap().body, "v2 body");
}

#[test]
fn reimport_with_duplicate_resolution_creates_second_note() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "v1 body", &["garden"]);
    let pack_v1 = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    let base_options = ImportOptions {
        selected_note_ids: vec![note_id.clone()],
        category_map: BTreeMap::new(),
        resolutions: BTreeMap::new(),
    };
    import_pack(&target, &pack_v1, &base_options).unwrap();

    let mut edited = get_note(&target, &note_id).unwrap();
    edited.body = "my fork".into();
    update_note(&target, edited).unwrap();

    let mut v2_note = source
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    v2_note.body = "v2 body".into();
    source.save_note(&v2_note).unwrap();
    let mut v2_spec = spec();
    v2_spec.version = "2.0.0".into();
    let pack_v2 = build_pack(&source, &v2_spec).unwrap();

    let mut dup_options = base_options.clone();
    dup_options
        .resolutions
        .insert(note_id.clone(), NoteResolution::Duplicate);
    let report = import_pack(&target, &pack_v2, &dup_options).unwrap();
    assert!(report.duplicated.contains(&note_id));
    // Original note still has the user's fork body.
    assert_eq!(get_note(&target, &note_id).unwrap().body, "my fork");
    // A second note now exists with the pack v2 body.
    let all = target.store.read_all_notes().unwrap();
    assert!(all.iter().any(|n| n.body == "v2 body"));
}
