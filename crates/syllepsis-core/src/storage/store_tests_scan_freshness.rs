//! Scan freshness: per-id refusals and load issues must reflect the disk as it is now, not as it
//! was at the last scan, and no note folder may silently vanish from the scan.

use super::*;
use crate::model::ObjectType;

fn store_with_note(dir: &Path, body: &str) -> (FsNoteStore, Note) {
    let store = FsNoteStore::open(dir).unwrap();
    let mut note = Note::new(ObjectType::Note, "copied", "syllepsis_001");
    note.body = body.into();
    store.write_note(&note).unwrap();
    (store, note)
}

#[test]
fn delete_refuses_a_duplicate_copy_created_after_the_last_scan_and_keeps_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let (store, note) = store_with_note(dir.path(), "original body");
    let original_path = dir.path().join(layout::note_filename(&note.id));
    let original_bytes = fs::read_to_string(&original_path).unwrap();
    // Finder "Duplicate" while the app runs: same frontmatter id, no rescan.
    let finder_copy_path = dir.path().join("copied copy.md");
    let finder_copy_bytes = original_bytes.replace("original body", "copy body");
    fs::write(&finder_copy_path, &finder_copy_bytes).unwrap();

    let result = store.delete_note(&note.id);

    assert!(
        matches!(result, Err(CoreError::InvalidBook(_))),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(&original_path).unwrap(), original_bytes);
    assert_eq!(
        fs::read_to_string(&finder_copy_path).unwrap(),
        finder_copy_bytes
    );
}

#[cfg(unix)]
#[test]
fn notes_in_a_symlinked_folder_outside_the_book_stay_indexed() {
    let dir = tempfile::tempdir().unwrap();
    let book_root = dir.path().join("book");
    let linked_folder = dir.path().join("dropbox-ideas");
    fs::create_dir_all(&book_root).unwrap();
    fs::create_dir_all(&linked_folder).unwrap();
    let (store, _) = store_with_note(&book_root, "at the root");
    let mut linked_note = Note::new(ObjectType::Note, "linked", "syllepsis_001");
    linked_note.body = "lives behind a symlink".into();
    fs::write(
        linked_folder.join(layout::note_filename(&linked_note.id)),
        frontmatter::serialize_note(&linked_note).unwrap(),
    )
    .unwrap();
    std::os::unix::fs::symlink(&linked_folder, book_root.join("Ideas")).unwrap();

    store.refresh().unwrap();

    assert_eq!(
        store.read_note(&linked_note.id).unwrap().body,
        "lives behind a symlink"
    );
    assert_eq!(store.read_all_notes().unwrap().len(), 2);
    assert!(store.load_issues().is_empty(), "{:?}", store.load_issues());
}

#[cfg(unix)]
#[test]
fn a_folder_linked_twice_inside_the_book_is_scanned_once() {
    let dir = tempfile::tempdir().unwrap();
    let (store, note) = store_with_note(dir.path(), "x");
    let sorted = dir.path().join("sorted");
    fs::create_dir_all(&sorted).unwrap();
    fs::rename(
        dir.path().join(layout::note_filename(&note.id)),
        sorted.join(layout::note_filename(&note.id)),
    )
    .unwrap();
    std::os::unix::fs::symlink(&sorted, dir.path().join("alias-of-sorted")).unwrap();

    store.refresh().unwrap();

    assert!(store.load_issues().is_empty(), "{:?}", store.load_issues());
    assert_eq!(store.read_note(&note.id).unwrap().body, "x");
}

#[cfg(unix)]
#[test]
fn a_symlink_to_a_folder_containing_the_book_is_reported_not_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let book_root = dir.path().join("book");
    fs::create_dir_all(&book_root).unwrap();
    let (store, _) = store_with_note(&book_root, "x");
    // Following this would rescan the whole parent tree (a home folder, `/`).
    std::os::unix::fs::symlink(dir.path(), book_root.join("parent-link")).unwrap();

    store.refresh().unwrap();

    let issues = store.load_issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].path, "parent-link");
    assert_eq!(store.read_all_notes().unwrap().len(), 1);
}

#[test]
fn refresh_clears_a_category_issue_once_the_file_is_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let bad_path = layout::categories_dir(dir.path()).join("broken.md");
    fs::create_dir_all(bad_path.parent().unwrap()).unwrap();
    fs::write(&bad_path, "---\nname: [unclosed\n---\n").unwrap();
    store.categories().unwrap();
    assert_eq!(store.load_issues().len(), 1);

    fs::remove_file(&bad_path).unwrap();
    store.refresh().unwrap();

    assert!(store.load_issues().is_empty(), "{:?}", store.load_issues());
}

#[test]
fn refresh_reports_a_category_file_broken_since_the_last_category_read() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let bad_path = layout::categories_dir(dir.path()).join("broken.md");
    fs::create_dir_all(bad_path.parent().unwrap()).unwrap();
    fs::write(&bad_path, "---\nname: [unclosed\n---\n").unwrap();

    store.refresh().unwrap();

    assert_eq!(store.load_issues().len(), 1, "{:?}", store.load_issues());
}
