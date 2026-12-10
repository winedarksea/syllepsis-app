//! Re-import must never silently replace a local edit: notes the pack has no baseline for, edits
//! outside the body, unmergeable Merge requests, PIN-locked notes and unparseable indexed notes.

use super::*;

fn book_key() -> crate::pinlock::BookKey {
    crate::pinlock::BookKey::new([11u8; 32], "test0001".to_string())
}

#[test]
fn reimporting_own_export_into_the_same_book_does_not_replace_the_note() {
    let (_d, book) = book();
    let note_id = add(&book, "Compost", "original body", &["garden"]);
    let mut pack = build_pack(&book, &spec()).unwrap();
    edit_local_body(&book, &note_id, "edited after export");
    pack.notes[0].title = "Other title".into();

    assert_eq!(
        note_import_status(&book, "garden-pack", &note_id).unwrap(),
        ImportStatus::LocallyModified
    );
    let report = import_pack(&book, &pack, &selected_options(&note_id)).unwrap();

    assert_eq!(report.skipped_locally_modified, vec![note_id.clone()]);
    let stored = get_note(&book, &note_id).unwrap();
    assert_eq!(stored.body, "edited after export");
    assert_eq!(stored.title, "Compost");
}

#[test]
fn existing_note_owned_by_another_pack_is_not_silently_overwritten() {
    let (_d, book) = book();
    let note_id = add(&book, "Compost", "from pack A", &["garden"]);
    let mut stored = book
        .store
        .read_note(&NoteId::parse(&note_id).unwrap())
        .unwrap();
    stored.metadata.packs.packs = vec!["other-pack".into()];
    book.save_note(&stored).unwrap();
    let mut pack = build_pack(&book, &spec()).unwrap();
    pack.notes[0].body = "from pack B".into();

    import_pack(&book, &pack, &selected_options(&note_id)).unwrap();

    assert_eq!(get_note(&book, &note_id).unwrap().body, "from pack A");
}

#[test]
fn duplicate_fork_is_not_overwritten_by_the_next_reimport() {
    let fixture = version_update_fixture();
    edit_local_body(&fixture.target, &fixture.note_id, "my fork");
    let duplicate_options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Duplicate,
    );
    import_pack(&fixture.target, &fixture.pack_v2, &duplicate_options).unwrap();

    // Re-import with the default (Skip) resolution: the fork carries no pack membership.
    import_pack(&fixture.target, &fixture.pack_v2, &fixture.base_options).unwrap();

    assert_eq!(
        get_note(&fixture.target, &fixture.note_id).unwrap().body,
        "my fork"
    );
}

fn edit_local_note(book: &Book, note_id: &str, edit: impl FnOnce(&mut crate::app::NoteDto)) {
    let mut edited = get_note(book, note_id).unwrap();
    edit(&mut edited);
    update_note(book, edited).unwrap();
}

type NamedLocalEdit = (&'static str, fn(&mut crate::app::NoteDto));

#[test]
fn local_title_summary_and_category_edits_count_as_local_modifications() {
    let edits: [NamedLocalEdit; 3] = [
        ("title", |note| note.title = "My title".into()),
        ("summary", |note| note.summary = "My summary".into()),
        ("categories", |note| note.categories.push("mine".into())),
    ];
    for (field, edit) in edits {
        let fixture = version_update_fixture();
        edit_local_note(&fixture.target, &fixture.note_id, edit);
        let edited = get_note(&fixture.target, &fixture.note_id).unwrap();

        assert_eq!(
            note_import_status(&fixture.target, "garden-pack", &fixture.note_id).unwrap(),
            ImportStatus::LocallyModified,
            "a local {field} edit must be detected"
        );
        import_pack(&fixture.target, &fixture.pack_v2, &fixture.base_options).unwrap();
        let after = get_note(&fixture.target, &fixture.note_id).unwrap();
        assert_eq!(after.title, edited.title, "{field}: title replaced");
        assert_eq!(after.summary, edited.summary, "{field}: summary replaced");
        assert_eq!(
            after.categories, edited.categories,
            "{field}: categories replaced"
        );
        assert_eq!(
            after.body, "v1 body",
            "{field}: note must be left untouched"
        );
    }
}

#[cfg(feature = "loro")]
#[test]
fn merge_is_offered_when_a_loro_baseline_exists() {
    let fixture = version_update_fixture();
    edit_local_body(&fixture.target, &fixture.note_id, "local edit");
    let preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert!(preview.notes[0]
        .available_resolutions
        .contains(&NoteResolution::Merge));
}

fn lock_imported_note(book: &Book, note_id: &str) {
    let id = NoteId::parse(note_id).unwrap();
    let mut note = book.store.read_note(&id).unwrap();
    crate::pinlock::encrypt_note(&mut note, &book_key()).unwrap();
    book.save_note(&note).unwrap();
}

#[test]
fn preview_flags_pin_locked_local_notes_as_locked_but_not_edited_ones() {
    let fixture = version_update_fixture();
    let plain_preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert_eq!(plain_preview.notes[0].status, ImportStatus::Update);
    assert!(!plain_preview.notes[0].locked);

    edit_local_body(&fixture.target, &fixture.note_id, "local edit");
    let edited_preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert_eq!(
        edited_preview.notes[0].status,
        ImportStatus::LocallyModified
    );
    assert!(!edited_preview.notes[0].locked, "an edit is not a PIN lock");

    lock_imported_note(&fixture.target, &fixture.note_id);
    let locked_preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
    assert_eq!(
        locked_preview.notes[0].status,
        ImportStatus::LocallyModified
    );
    assert!(locked_preview.notes[0].locked);
}

#[test]
fn overwrite_merge_and_commentary_skip_a_pin_locked_note_and_report_it() {
    for resolution in [
        NoteResolution::Overwrite,
        NoteResolution::Merge,
        NoteResolution::Commentary,
    ] {
        let fixture = version_update_fixture();
        lock_imported_note(&fixture.target, &fixture.note_id);
        let id = NoteId::parse(&fixture.note_id).unwrap();
        let locked_before = fixture.target.store.read_note(&id).unwrap();
        let options = option_with_resolution(&fixture.base_options, &fixture.note_id, resolution);

        let preview = preview_import(&fixture.target, &fixture.pack_v2).unwrap();
        assert_eq!(
            preview.notes[0].available_resolutions,
            vec![NoteResolution::Skip, NoteResolution::Duplicate]
        );

        let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();
        assert_eq!(
            report.skipped_pin_locked,
            vec![fixture.note_id.clone()],
            "{resolution:?} must be skipped for a locked note"
        );
        assert!(report.overwritten.is_empty() && report.merged.is_empty());
        assert!(report.commentary_created.is_empty());
        assert!(
            fixture
                .target
                .read_all_commentary_notes()
                .unwrap()
                .is_empty(),
            "{resolution:?}: nothing may be written beside a locked note"
        );

        let locked_after = fixture.target.store.read_note(&id).unwrap();
        assert_eq!(locked_after.body, locked_before.body, "{resolution:?}");
        assert_eq!(locked_after.title, locked_before.title, "{resolution:?}");
        assert!(locked_after.is_pin_locked());
        assert_eq!(
            crate::pinlock::decrypt_note(&locked_after, &book_key())
                .unwrap()
                .body,
            "v1 body"
        );
    }
}

#[test]
fn indexed_note_that_fails_to_parse_is_not_classified_new_or_overwritten() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "pack body", &["garden"]);
    let pack = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    import_pack(&target, &pack, &selected_options(&note_id)).unwrap();
    let id = NoteId::parse(&note_id).unwrap();
    let path = target.root.join(crate::storage::layout::note_filename(&id));
    let original = std::fs::read_to_string(&path).unwrap();
    // A git conflict marker inside the frontmatter: the id line still reads, the YAML does not.
    let broken = original.replacen(
        "\ntitle:",
        "\n<<<<<<< HEAD\ntitle: ours\n=======\ntitle: theirs\n>>>>>>> remote\ntitle:",
        1,
    );
    std::fs::write(&path, &broken).unwrap();
    assert!(
        target.store.read_note(&id).is_err(),
        "fixture must not parse"
    );

    assert!(note_import_status(&target, "garden-pack", &note_id).is_err());
    assert!(import_pack(&target, &pack, &selected_options(&note_id)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
}

#[test]
fn duplicate_of_a_pin_locked_note_leaves_the_original_sealed() {
    let fixture = version_update_fixture();
    lock_imported_note(&fixture.target, &fixture.note_id);
    let options = option_with_resolution(
        &fixture.base_options,
        &fixture.note_id,
        NoteResolution::Duplicate,
    );

    let report = import_pack(&fixture.target, &fixture.pack_v2, &options).unwrap();

    assert_eq!(report.duplicated, vec![fixture.note_id.clone()]);
    let id = NoteId::parse(&fixture.note_id).unwrap();
    let original = fixture.target.store.read_note(&id).unwrap();
    assert!(original.is_pin_locked());
    assert_eq!(
        crate::pinlock::decrypt_note(&original, &book_key())
            .unwrap()
            .body,
        "v1 body"
    );
}
