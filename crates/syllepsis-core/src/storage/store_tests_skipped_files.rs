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

    assert_eq!(store.worlds().unwrap(), vec![good.clone()]);
    let issues = store.load_issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].path, "_worlds/broken.md");
    assert_eq!(
        fs::read_to_string(&bad_path).unwrap(),
        BAD_FRONTMATTER_BYTES
    );

    // Repairing the file in place clears the issue on the next scan; `refresh()` rescans worlds.
    let repaired = World::image("broken", "Repaired", "other-uuid", (1, 1));
    fs::write(&bad_path, serialize_world(&repaired).unwrap()).unwrap();
    store.refresh().unwrap();
    assert!(store.load_issues().is_empty());
    let mut worlds = store.worlds().unwrap();
    worlds.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(worlds, vec![repaired, good]);
}

#[test]
fn write_world_refuses_to_overwrite_an_unreadable_world_file() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let bad_path = layout::worlds_dir(dir.path()).join("floor.md");
    fs::create_dir_all(bad_path.parent().unwrap()).unwrap();
    fs::write(&bad_path, BAD_FRONTMATTER_BYTES).unwrap();

    let error = store
        .write_world(&World::image("floor", "Floor", "uuid", (1, 1)))
        .unwrap_err();

    assert!(error.to_string().contains("floor.md"), "{error}");
    assert_eq!(
        fs::read_to_string(&bad_path).unwrap(),
        BAD_FRONTMATTER_BYTES
    );
}

#[test]
fn write_category_refuses_to_overwrite_an_unreadable_category_file() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let bad_path = layout::categories_dir(dir.path()).join("garden.md");
    fs::create_dir_all(bad_path.parent().unwrap()).unwrap();
    fs::write(&bad_path, BAD_FRONTMATTER_BYTES).unwrap();

    let error = store.write_category(&Category::new("garden")).unwrap_err();

    assert!(error.to_string().contains("garden.md"), "{error}");
    assert_eq!(
        fs::read_to_string(&bad_path).unwrap(),
        BAD_FRONTMATTER_BYTES
    );
    // A readable file is still overwritten normally.
    fs::remove_file(&bad_path).unwrap();
    store.write_category(&Category::new("garden")).unwrap();
    let mut renamed = Category::new("garden");
    renamed.long_name = "Garden beds".into();
    store.write_category(&renamed).unwrap();
    assert_eq!(store.read_category("garden").unwrap(), renamed);
}

#[test]
fn load_issues_excluding_worlds_omits_only_world_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    fs::create_dir_all(layout::worlds_dir(dir.path())).unwrap();
    fs::write(
        layout::worlds_dir(dir.path()).join("broken.md"),
        BAD_FRONTMATTER_BYTES,
    )
    .unwrap();
    store.refresh().unwrap();

    assert_eq!(store.load_issues().len(), 1);
    assert!(store.load_issues_excluding_worlds().is_empty());
    assert_eq!(
        store.commentary_and_world_scan_issue_paths(),
        vec!["_worlds/broken.md".to_string()]
    );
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

/// AppleDouble bytes as macOS writes them: a binary header that is not valid UTF-8.
const APPLEDOUBLE_BYTES: &[u8] = &[0x00, 0x05, 0x16, 0x07, 0x00, 0x02, 0x00, 0x00, 0xff, 0xfe];

#[test]
fn appledouble_companions_of_notes_and_categories_are_neither_loaded_nor_reported() {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    let category = Category::new("travel");
    store.write_category(&category).unwrap();
    fs::write(
        layout::categories_dir(dir.path()).join("._travel.md"),
        APPLEDOUBLE_BYTES,
    )
    .unwrap();
    let companion_of_a_note = dir.path().join("._note-a-01kxzaym279kkvscwgv6z40epn.md");
    fs::write(&companion_of_a_note, APPLEDOUBLE_BYTES).unwrap();

    assert_eq!(store.categories().unwrap(), vec![category]);
    assert!(store.read_all_notes().unwrap().is_empty());
    assert!(store.load_issues().is_empty(), "{:?}", store.load_issues());
    // Left alone on disk: it belongs to whatever tool wrote it.
    assert_eq!(fs::read(&companion_of_a_note).unwrap(), APPLEDOUBLE_BYTES);
}
