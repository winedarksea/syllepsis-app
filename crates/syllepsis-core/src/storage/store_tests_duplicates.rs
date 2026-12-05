//! Two files carrying the same frontmatter id (sync conflict copies, Finder duplicates). Neither
//! copy may silently win: both are reported, and every per-id operation refuses until the user
//! resolves it, so no save can overwrite one copy with the other and no delete can resurrect.

use super::*;
use crate::model::ObjectType;

struct DuplicatedNoteFixture {
    _dir: tempfile::TempDir,
    store: FsNoteStore,
    note: Note,
    canonical_path: PathBuf,
    canonical_bytes: String,
    conflict_copy_path: PathBuf,
    conflict_copy_bytes: String,
}

fn duplicated_note_fixture() -> DuplicatedNoteFixture {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let mut note = Note::new(ObjectType::Note, "duplicated", "syllepsis_001");
    note.body = "canonical body".into();
    store.write_note(&note).unwrap();

    let canonical_path = dir.path().join(layout::note_filename(&note.id));
    let canonical_bytes = fs::read_to_string(&canonical_path).unwrap();
    // A sync conflict copy in a subfolder, with diverged content.
    let conflict_copy_path = dir.path().join("conflicts/duplicated (conflict copy).md");
    fs::create_dir_all(conflict_copy_path.parent().unwrap()).unwrap();
    let conflict_copy_bytes = canonical_bytes.replace("canonical body", "conflict copy body");
    fs::write(&conflict_copy_path, &conflict_copy_bytes).unwrap();
    store.refresh().unwrap();

    DuplicatedNoteFixture {
        _dir: dir,
        store,
        note,
        canonical_path,
        canonical_bytes,
        conflict_copy_path,
        conflict_copy_bytes,
    }
}

fn assert_both_copies_untouched(fixture: &DuplicatedNoteFixture) {
    assert_eq!(
        fs::read_to_string(&fixture.canonical_path).unwrap(),
        fixture.canonical_bytes
    );
    assert_eq!(
        fs::read_to_string(&fixture.conflict_copy_path).unwrap(),
        fixture.conflict_copy_bytes
    );
}

#[test]
fn duplicate_ids_are_reported_as_load_issues_naming_both_paths() {
    let fixture = duplicated_note_fixture();
    let canonical_relative = fixture.store.relative_path(&fixture.canonical_path);
    let copy_relative = fixture.store.relative_path(&fixture.conflict_copy_path);

    let issues = fixture.store.load_issues();
    assert_eq!(issues.len(), 2, "one issue per copy: {issues:?}");
    for issue in &issues {
        assert_eq!(issue.ulid.as_deref(), Some(fixture.note.id.ulid()));
        assert!(
            issue.error.contains(&canonical_relative) && issue.error.contains(&copy_relative),
            "each issue must name both files: {issue:?}"
        );
    }
    let mut issue_paths: Vec<&str> = issues.iter().map(|issue| issue.path.as_str()).collect();
    issue_paths.sort();
    let mut expected = vec![canonical_relative.as_str(), copy_relative.as_str()];
    expected.sort();
    assert_eq!(issue_paths, expected);
}

#[test]
fn reading_a_duplicated_id_refuses_instead_of_picking_a_copy() {
    let fixture = duplicated_note_fixture();
    let read_error = fixture.store.read_note(&fixture.note.id).unwrap_err();
    assert!(
        !matches!(read_error, CoreError::NotFound(_)),
        "a duplicated note exists; it must never look absent: {read_error}"
    );
    assert!(fixture.store.read_note_if_exists(&fixture.note.id).is_err());
    assert!(
        fixture.store.read_all_notes().unwrap().is_empty(),
        "neither copy may stand in for the note"
    );
    // The id still exists as far as listing callers are concerned, so nothing recreates it.
    assert_eq!(
        fixture.store.indexed_note_ids_including_unparseable(),
        vec![fixture.note.id.clone()]
    );
}

#[test]
fn saving_a_duplicated_id_refuses_and_leaves_both_copies() {
    let fixture = duplicated_note_fixture();
    let mut edited = fixture.note.clone();
    edited.body = "edited in the app".into();
    assert!(fixture.store.write_note(&edited).is_err());
    assert_both_copies_untouched(&fixture);
}

#[test]
fn deleting_a_duplicated_id_refuses_and_leaves_both_copies() {
    let fixture = duplicated_note_fixture();
    assert!(fixture.store.delete_note(&fixture.note.id).is_err());
    assert_both_copies_untouched(&fixture);
}

#[test]
fn resolving_the_duplicate_restores_normal_operation() {
    let fixture = duplicated_note_fixture();
    fs::remove_file(&fixture.conflict_copy_path).unwrap();
    fixture.store.refresh().unwrap();

    assert!(fixture.store.load_issues().is_empty());
    assert_eq!(
        fixture.store.read_note(&fixture.note.id).unwrap().body,
        "canonical body"
    );
    let mut edited = fixture.note.clone();
    edited.body = "saved after resolving".into();
    fixture.store.write_note(&edited).unwrap();
    assert_eq!(
        fixture.store.read_note(&fixture.note.id).unwrap().body,
        "saved after resolving"
    );
}
