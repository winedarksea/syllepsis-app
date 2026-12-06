//! Import refuses before writing anything when any selected note cannot be classified safely, and
//! never writes over a note file the store could not index.

use super::*;

/// A frontmatter the id-only index scan cannot read: a git conflict marker breaks the YAML.
fn conflicted_note_file_content(original: &str) -> String {
    original.replacen(
        "\nid:",
        "\n<<<<<<< HEAD\nid: ours\n=======\nid: theirs\n>>>>>>> remote\nid:",
        1,
    )
}

#[test]
fn unindexed_note_file_with_the_pack_id_is_never_overwritten() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "pack body", &["garden"]);
    let pack = build_pack(&source, &spec()).unwrap();
    let id = NoteId::parse(&note_id).unwrap();
    let source_file = source.root.join(crate::storage::layout::note_filename(&id));

    let (target_dir, target) = book();
    drop(target);
    let target_file = target_dir
        .path()
        .join(crate::storage::layout::note_filename(&id));
    let conflicted = conflicted_note_file_content(&std::fs::read_to_string(&source_file).unwrap());
    std::fs::write(&target_file, &conflicted).unwrap();
    // A fresh open re-scans: the conflicted file cannot be indexed under any id.
    let target = Book::open(target_dir.path()).unwrap();
    assert!(target.store.read_note_if_exists(&id).unwrap().is_none());
    assert!(!target.store.unparseable_note_paths().is_empty());

    assert!(preview_import(&target, &pack).is_err());
    assert!(import_pack(&target, &pack, &selected_options(&note_id)).is_err());
    assert_eq!(std::fs::read_to_string(&target_file).unwrap(), conflicted);
}

#[test]
fn unclassifiable_note_late_in_the_pack_stops_the_import_before_any_write() {
    let (_d, source) = book();
    let first_id = add(&source, "Alpha", "alpha body", &["garden"]);
    let second_id = add(&source, "Beta", "beta body", &["garden"]);
    let mut pack = build_pack(&source, &spec()).unwrap();
    // Classification order follows the pack: put the healthy note first.
    pack.notes.sort_by_key(|note| note.id != first_id);

    let (_d2, target) = book();
    let second = NoteId::parse(&second_id).unwrap();
    let mut existing_second = target_note_with_id(&target, &second);
    existing_second.body = "local beta".into();
    target.save_note(&existing_second).unwrap();
    let second_path = target
        .store
        .indexed_note_file_path(&second)
        .unwrap()
        .unwrap();
    let broken = std::fs::read_to_string(&second_path).unwrap().replacen(
        "\ntitle:",
        "\n<<<<<<< HEAD\ntitle: x\n=======\ntitle:",
        1,
    );
    std::fs::write(&second_path, &broken).unwrap();

    let options = ImportOptions {
        selected_note_ids: vec![first_id.clone(), second_id.clone()],
        ..Default::default()
    };
    assert!(import_pack(&target, &pack, &options).is_err());

    let first = NoteId::parse(&first_id).unwrap();
    assert!(
        target.store.read_note_if_exists(&first).unwrap().is_none(),
        "no note may be written before every selected note classifies"
    );
    assert!(pack_manifest(&target).notes.is_empty());
    assert_eq!(std::fs::read_to_string(&second_path).unwrap(), broken);
}

#[test]
fn malformed_note_id_late_in_the_pack_stops_the_import_before_any_write() {
    let (_d, source) = book();
    let first_id = add(&source, "Alpha", "alpha body", &["garden"]);
    let mut pack = build_pack(&source, &spec()).unwrap();
    let mut hostile = pack.notes[0].clone();
    hostile.id = "../escape".into();
    pack.notes.push(hostile);

    let (_d2, target) = book();
    let options = ImportOptions {
        selected_note_ids: vec![first_id.clone(), "../escape".into()],
        ..Default::default()
    };
    assert!(import_pack(&target, &pack, &options).is_err());
    let first = NoteId::parse(&first_id).unwrap();
    assert!(target.store.read_note_if_exists(&first).unwrap().is_none());
}

/// A local note that happens to share an id with a pack note (as after a sync from a device
/// that imported the pack).
fn target_note_with_id(target: &Book, id: &NoteId) -> crate::model::Note {
    let mut note = crate::model::Note::new(
        ObjectType::Note,
        "Beta",
        target.config.markdown.dialect_version.clone(),
    );
    note.id = id.clone();
    note
}

#[test]
fn unreadable_category_file_survives_pack_import_with_its_privacy_flags() {
    let (_d, source) = book();
    let note_id = add(&source, "Compost", "pack body", &["garden"]);
    source
        .store
        .write_category(&Category::new("garden"))
        .unwrap();
    let pack = build_pack(&source, &spec()).unwrap();

    let (_d2, target) = book();
    let mut private_category = Category::new("garden");
    private_category.hidden = true;
    private_category.exclude_from_search = true;
    private_category.exclude_from_publish = true;
    target.store.write_category(&private_category).unwrap();
    let category_path = crate::storage::layout::categories_dir(&target.root)
        .join(crate::storage::layout::category_filename("garden").unwrap());
    let readable = std::fs::read_to_string(&category_path).unwrap();
    assert!(readable.contains("hidden: true"), "{readable}");
    // A git conflict in the frontmatter makes the file unparseable without touching its flags.
    let conflicted = readable.replacen(
        "\nname:",
        "\n<<<<<<< HEAD\nname: ours\n=======\nname: theirs\n>>>>>>> remote\nname:",
        1,
    );
    std::fs::write(&category_path, &conflicted).unwrap();
    assert!(target.store.read_category("garden").is_err());

    let error = import_pack(&target, &pack, &selected_options(&note_id)).unwrap_err();

    assert!(error.to_string().contains("garden"), "{error}");
    assert_eq!(std::fs::read_to_string(&category_path).unwrap(), conflicted);
    let id = NoteId::parse(&note_id).unwrap();
    assert!(
        target.store.read_note_if_exists(&id).unwrap().is_none(),
        "the import must stop before writing any note"
    );
    // Resolving the conflict back to the local side restores the private category intact.
    std::fs::write(&category_path, &readable).unwrap();
    assert_eq!(
        target.store.read_category("garden").unwrap(),
        private_category
    );
}
