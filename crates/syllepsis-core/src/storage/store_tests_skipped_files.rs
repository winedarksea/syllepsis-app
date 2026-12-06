//! One bad commentary, category or world file must never make the book (or its category view)
//! unopenable: it is skipped, reported through `load_issues`, and left untouched on disk. Also
//! covers the note scan surviving a symlinked directory cycle.

use super::*;
use crate::model::{CommentaryKind, CommentaryMetadata, CommentarySource, ObjectType};
use crate::storage::Book;

const BAD_FRONTMATTER_BYTES: &str = "---\nid: [unclosed\n---\nbody";

#[test]
fn bad_category_file_is_skipped_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let good = Category::new("electrical");
    store.write_category(&good).unwrap();
    let bad_path = layout::categories_dir(dir.path()).join("broken.md");
    fs::write(&bad_path, BAD_FRONTMATTER_BYTES).unwrap();

    assert_eq!(store.categories().unwrap(), vec![good]);
    let issues = store.load_issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].path, "_categories/broken.md");
    assert_eq!(
        fs::read_to_string(&bad_path).unwrap(),
        BAD_FRONTMATTER_BYTES
    );

    // Fixing the file clears the issue on the next scan.
    fs::remove_file(&bad_path).unwrap();
    store.categories().unwrap();
    assert!(store.load_issues().is_empty());
}

#[test]
fn bad_world_file_is_skipped_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let good = World::image("floor", "Floor", "backdrop-uuid", (3, 2));
    store.write_world(&good).unwrap();
    let bad_path = layout::worlds_dir(dir.path()).join("broken.md");
    fs::write(&bad_path, BAD_FRONTMATTER_BYTES).unwrap();

    assert_eq!(store.worlds().unwrap(), vec![good]);
    let issues = store.load_issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].path, "_worlds/broken.md");
    assert_eq!(store.world_scan_issue_count(), 1);
    assert_eq!(
        fs::read_to_string(&bad_path).unwrap(),
        BAD_FRONTMATTER_BYTES
    );

    // Fixing the file clears the issue on the next scan; `refresh()` rescans worlds too.
    fs::remove_file(&bad_path).unwrap();
    store.refresh().unwrap();
    assert!(store.load_issues().is_empty());
}

#[test]
fn bad_commentary_file_does_not_block_opening_the_book() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "B").unwrap();
    let parent = book.new_note(ObjectType::Note, "parent").unwrap();
    let good_commentary = book
        .new_commentary_note(
            "a comment",
            CommentaryMetadata::new(
                parent.id.clone(),
                CommentaryKind::Comment,
                CommentarySource::User,
            ),
        )
        .unwrap();
    let bad_path = layout::commentary_dir(&book.root).join("broken.md");
    fs::write(&bad_path, BAD_FRONTMATTER_BYTES).unwrap();
    let root = book.root.clone();
    drop(book);

    let reopened = Book::open(&root).expect("one bad commentary file must not block the book");
    let commentary_ids: Vec<NoteId> = reopened
        .read_all_commentary_notes()
        .unwrap()
        .into_iter()
        .map(|note| note.id)
        .collect();
    assert_eq!(commentary_ids, vec![good_commentary.id]);
    let issues = reopened.store.load_issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].path, "_commentary/broken.md");
    assert_eq!(
        fs::read_to_string(&bad_path).unwrap(),
        BAD_FRONTMATTER_BYTES
    );
}

#[cfg(unix)]
#[test]
fn symlinked_directory_cycle_is_scanned_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let mut note = Note::new(ObjectType::Note, "n", "syllepsis_001");
    note.body = "x".into();
    store.write_note(&note).unwrap();
    let subfolder = dir.path().join("sorted");
    fs::create_dir_all(&subfolder).unwrap();
    std::os::unix::fs::symlink(dir.path(), subfolder.join("back-to-root")).unwrap();

    // The OS caps symlink resolution depth (ELOOP), so a naive walk terminates on macOS/Linux,
    // but only after collecting the same note once per loop level, which then reads as a
    // duplicate id. Exactly one path proves the walk did not follow the link.
    let scan = store.scan_note_files().unwrap();
    assert_eq!(scan.files.len(), 1, "{:?}", scan.files);
    assert!(scan.unfollowed_folder_issues.is_empty());

    store.refresh().unwrap();
    let notes = store.read_all_notes().unwrap();
    assert_eq!(
        notes.len(),
        1,
        "the note is found once, not via the symlink"
    );
    assert!(store.load_issues().is_empty());
}
