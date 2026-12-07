use super::*;
use crate::model::ObjectType;

fn temp_store() -> (tempfile::TempDir, FsNoteStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    (dir, store)
}

#[test]
fn writes_reads_and_deletes_a_note() {
    let (_dir, store) = temp_store();
    let mut note = Note::new(ObjectType::Note, "first", "syllepsis_001");
    note.body = "body text".into();
    store.write_note(&note).unwrap();

    let read = store.read_note(&note.id).unwrap();
    assert_eq!(read.body, "body text");
    assert_eq!(store.read_all_notes().unwrap().len(), 1);

    store.delete_note(&note.id).unwrap();
    assert!(store.read_note(&note.id).is_err());
}

#[test]
fn corrupt_note_is_skipped_and_reported_without_touching_the_file() {
    let (dir, store) = temp_store();
    let mut good = Note::new(ObjectType::Note, "good", "syllepsis_001");
    good.body = "fine".into();
    store.write_note(&good).unwrap();

    // Valid YAML with a valid id, but an unrecognized `type` — the id-only scan (which
    // ignores unknown fields) succeeds while the full `parse_note` fails.
    let corrupt_path = dir
        .path()
        .join("note-corrupt-01hqzzzzzzzzzzzzzzzzzzzzzz.md");
    let corrupt_bytes = "---\nid: note-corrupt-01hqzzzzzzzzzzzzzzzzzzzzzz\ntype: definitely_not_a_real_type\n---\nbody";
    fs::write(&corrupt_path, corrupt_bytes).unwrap();
    store.refresh().unwrap();

    let notes = store.read_all_notes().unwrap();
    assert_eq!(
        notes.len(),
        1,
        "the corrupt note must not appear in results"
    );
    assert_eq!(notes[0].body, "fine");

    let issues = store.load_issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "note-corrupt-01hqzzzzzzzzzzzzzzzzzzzzzz.md");
    assert_eq!(
        issues[0].ulid.as_deref(),
        Some("01hqzzzzzzzzzzzzzzzzzzzzzz")
    );

    // The file itself is left byte-identical on disk.
    assert_eq!(fs::read_to_string(&corrupt_path).unwrap(), corrupt_bytes);
}

#[test]
fn note_with_unparseable_id_is_reported() {
    let (dir, store) = temp_store();
    let bad_id_path = dir.path().join("garbage.md");
    fs::write(&bad_id_path, "---\nid: not-a-real-id\n---\nbody").unwrap();
    store.refresh().unwrap();

    assert!(store.read_all_notes().unwrap().is_empty());
    let issues = store.load_issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "garbage.md");
    assert_eq!(issues[0].ulid, None);
}

#[test]
fn retitle_renames_file_but_keeps_identity() {
    let (dir, store) = temp_store();
    let mut note = Note::new(ObjectType::Note, "old title", "syllepsis_001");
    store.write_note(&note).unwrap();
    let old_path = dir.path().join(layout::note_filename(&note.id));
    assert!(old_path.exists());

    note.retitle("a much newer title");
    store.write_note(&note).unwrap();
    let new_path = dir.path().join(layout::note_filename(&note.id));
    assert!(new_path.exists());
    assert!(!old_path.exists(), "stale slug filename should be removed");
    // Still resolvable by identity.
    assert_eq!(
        store.read_note(&note.id).unwrap().title,
        "a much newer title"
    );
}

#[test]
fn case_only_rename_round_trip_keeps_the_note() {
    let (dir, store) = temp_store();
    let mut note = Note::new(ObjectType::Note, "case only rename", "syllepsis_001");
    note.body = "precious body".into();
    store.write_note(&note).unwrap();

    // An external tool (or a sync round-trip through a case-insensitive remote) can leave the
    // file under a differently-cased name. The index then points at that spelling while
    // `write_note` still targets the canonical lowercase one — on APFS/NTFS both are the
    // *same* file, so the stale-name cleanup must not delete what was just written.
    let canonical_path = dir.path().join(layout::note_filename(&note.id));
    let recased_path = dir
        .path()
        .join(format!("{}.md", note.id.as_str().to_uppercase()));
    fs::rename(&canonical_path, &recased_path).unwrap();
    store.refresh().unwrap();

    note.body = "updated body".into();
    store.write_note(&note).unwrap();

    assert_eq!(store.read_note(&note.id).unwrap().body, "updated body");
    // And it survives a fresh scan from disk, under whichever spelling the OS kept.
    store.refresh().unwrap();
    let notes = store.read_all_notes().unwrap();
    assert_eq!(notes.len(), 1, "the note must still exist exactly once");
    assert_eq!(notes[0].body, "updated body");
}

#[test]
fn same_file_check_falls_back_to_case_insensitive_names() {
    let dir = tempfile::tempdir().unwrap();
    // Neither path exists, so canonicalization fails and the name comparison decides.
    let lower = dir.path().join("note-a-01hq.md");
    let upper = dir.path().join("NOTE-A-01HQ.md");
    let other = dir.path().join("note-b-01hq.md");
    assert!(refers_to_same_file(&lower, &upper));
    assert!(!refers_to_same_file(&lower, &other));
}

#[test]
fn resolves_after_external_rename() {
    let (dir, store) = temp_store();
    let mut note = Note::new(ObjectType::Note, "n", "syllepsis_001");
    note.body = "x".into();
    store.write_note(&note).unwrap();

    // Simulate an external tool renaming the file (identity stays in frontmatter).
    let original = dir.path().join(layout::note_filename(&note.id));
    let renamed = dir.path().join("totally-different-name.md");
    fs::rename(&original, &renamed).unwrap();
    store.refresh().unwrap();

    assert_eq!(store.read_note(&note.id).unwrap().body, "x");
}

#[test]
fn external_delete_is_pruned_from_aggregate_reads() {
    let (dir, store) = temp_store();
    let mut note = Note::new(ObjectType::Note, "n", "syllepsis_001");
    note.body = "x".into();
    store.write_note(&note).unwrap();

    fs::remove_file(dir.path().join(layout::note_filename(&note.id))).unwrap();

    assert!(store.read_all_notes().unwrap().is_empty());
    assert!(matches!(
        store.read_note(&note.id).unwrap_err(),
        CoreError::NotFound(_)
    ));
}

#[test]
fn categories_round_trip() {
    let (_dir, store) = temp_store();
    let mut cat = Category::new("electrical");
    cat.long_name = "Electrical Systems".into();
    store.write_category(&cat).unwrap();
    assert_eq!(store.categories().unwrap(), vec![cat.clone()]);
    assert_eq!(store.read_category("electrical").unwrap(), cat);
}

#[test]
fn worlds_round_trip_and_delete() {
    let (_dir, store) = temp_store();
    let w = World::image("firstfloor", "First Floor", "drawing-1", (1024, 768));
    store.write_world(&w).unwrap();
    assert_eq!(store.worlds().unwrap(), vec![w]);
    store.delete_world("firstfloor").unwrap();
    assert!(store.worlds().unwrap().is_empty());
}

#[test]
fn world_body_survives_a_read_modify_write_through_the_store() {
    let (_dir, store) = temp_store();
    let mut world = World::image("firstfloor", "First Floor", "drawing-1", (1024, 768));
    world.body = "Kitchen is on the north side.\n\n- stairs".into();
    store.write_world(&world).unwrap();

    // Read the world back from disk, edit a frontmatter field, and write it again.
    let mut reloaded = store.worlds().unwrap().remove(0);
    assert_eq!(reloaded.body, world.body);
    reloaded.display_name = "Ground Floor".into();
    store.write_world(&reloaded).unwrap();

    let after = store.read_world("firstfloor").unwrap();
    assert_eq!(after.display_name, "Ground Floor");
    assert_eq!(after.body, world.body);
}

#[test]
fn location_lookup_round_trips_and_ignores_world_files() {
    let (_dir, store) = temp_store();
    // A stored world file must not be misread as a lookup row (and vice versa).
    store
        .write_world(&World::image("firstfloor", "First Floor", "d-1", (10, 10)))
        .unwrap();
    let mut lookup = LocationLookup::new();
    lookup.upsert(crate::spatial::LookupEntry::new(
        "kitchen",
        "firstfloor",
        0.4,
        0.3,
    ));
    store.write_location_lookup(&lookup).unwrap();

    assert_eq!(
        store.read_location_lookup().unwrap().entries(),
        lookup.entries()
    );
    // The lookup CSV is not picked up by the world scan.
    assert_eq!(store.worlds().unwrap().len(), 1);
}

/// Category/world names come from imported packs and remote sync payloads, so a traversing
/// name must be refused on *both* boundaries: the write path (no file outside the book) and
/// the read path (no reading a file outside the book).
#[test]
fn hostile_category_names_are_rejected_on_write_and_read() {
    let enclosing = tempfile::tempdir().unwrap();
    let book_root = enclosing.path().join("book");
    fs::create_dir_all(&book_root).unwrap();
    // A file beside the book root that a traversing name would target.
    let outside = enclosing.path().join("secret.md");
    fs::write(&outside, "---\nname: secret\n---\n").unwrap();
    let store = FsNoteStore::open(&book_root).unwrap();

    // `_categories/../../secret` is exactly the decoy file beside the book root.
    for hostile in [
        "../../secret",
        "../secret",
        "../../etc/passwd",
        "sub/evil",
        "..",
        ".",
        "",
    ] {
        let mut category = Category::new("placeholder");
        category.name = hostile.to_string();
        assert!(
            matches!(
                store.write_category(&category).unwrap_err(),
                CoreError::InvalidId(_)
            ),
            "write_category must reject {hostile:?}"
        );
        assert!(
            matches!(
                store.read_category(hostile).unwrap_err(),
                CoreError::InvalidId(_)
            ),
            "read_category must reject {hostile:?}"
        );
        assert!(
            store.delete_category(hostile).is_err(),
            "delete_category must reject {hostile:?}"
        );
    }

    // Nothing new appeared beside the book, and the neighbouring file is untouched.
    let mut siblings: Vec<String> = fs::read_dir(enclosing.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    siblings.sort();
    assert_eq!(siblings, vec!["book".to_string(), "secret.md".to_string()]);
    assert_eq!(
        fs::read_to_string(&outside).unwrap(),
        "---\nname: secret\n---\n"
    );
}

#[test]
fn hostile_world_ids_are_rejected_on_write_and_delete() {
    let (_dir, store) = temp_store();
    let mut world = World::image("firstfloor", "First Floor", "drawing-1", (10, 10));
    world.id = "../../evil".into();
    assert!(matches!(
        store.write_world(&world).unwrap_err(),
        CoreError::InvalidId(_)
    ));
    assert!(matches!(
        store.delete_world("../../evil").unwrap_err(),
        CoreError::InvalidId(_)
    ));
}

#[test]
fn missing_lookup_is_empty() {
    let (_dir, store) = temp_store();
    assert!(store.read_location_lookup().unwrap().entries().is_empty());
}
