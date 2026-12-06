use super::*;
use crate::model::ObjectType;

const CORRUPT_BODY_NOTE_ID: &str = "note-corrupt-01hqzzzzzzzzzzzzzzzzzzzzzz";

fn temp_store() -> (tempfile::TempDir, FsNoteStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = FsNoteStore::open(dir.path()).unwrap();
    (dir, store)
}

fn write_saved_note(store: &FsNoteStore, title: &str) -> Note {
    let mut note = Note::new(ObjectType::Note, title, "syllepsis_001");
    note.body = format!("{title} body");
    store.write_note(&note).unwrap();
    note
}

/// A file with a readable frontmatter id but an invalid `type`, so it is indexed yet fails
/// `parse_note`.
fn write_corrupt_body_note(dir: &Path) -> PathBuf {
    let path = dir.join(format!("{CORRUPT_BODY_NOTE_ID}.md"));
    fs::write(
        &path,
        format!("---\nid: {CORRUPT_BODY_NOTE_ID}\ntype: definitely_not_a_real_type\n---\nbody"),
    )
    .unwrap();
    path
}

#[test]
fn read_note_if_exists_returns_the_note_when_present() {
    let (_dir, store) = temp_store();
    let note = write_saved_note(&store, "present");
    let read = store.read_note_if_exists(&note.id).unwrap().unwrap();
    assert_eq!(read.body, "present body");
}

#[test]
fn read_note_if_exists_returns_none_for_unindexed_and_externally_deleted_notes() {
    let (dir, store) = temp_store();
    let never_written = NoteId::generate("note", "never written");
    assert!(store.read_note_if_exists(&never_written).unwrap().is_none());

    let note = write_saved_note(&store, "deleted outside the app");
    fs::remove_file(dir.path().join(layout::note_filename(&note.id))).unwrap();
    assert!(store.read_note_if_exists(&note.id).unwrap().is_none());
}

#[test]
fn read_note_if_exists_returns_err_for_an_unparseable_note() {
    let (dir, store) = temp_store();
    write_corrupt_body_note(dir.path());
    store.refresh().unwrap();
    let corrupt_id = NoteId::parse(CORRUPT_BODY_NOTE_ID).unwrap();
    assert!(store.read_note_if_exists(&corrupt_id).is_err());
}

#[test]
fn read_note_if_exists_returns_err_for_a_non_not_found_io_error() {
    let (dir, store) = temp_store();
    let note = write_saved_note(&store, "replaced by a directory");
    let note_path = dir.path().join(layout::note_filename(&note.id));
    fs::remove_file(&note_path).unwrap();
    // Reading a directory fails with an I/O error that is not `NotFound`.
    fs::create_dir(&note_path).unwrap();
    assert!(store.read_note_if_exists(&note.id).is_err());
}

#[test]
fn indexed_ids_include_unparseable_notes_and_id_less_files_are_listed_by_path() {
    let (dir, store) = temp_store();
    let good = write_saved_note(&store, "good");
    write_corrupt_body_note(dir.path());
    fs::write(dir.path().join("no-frontmatter.md"), "just text").unwrap();
    store.refresh().unwrap();

    let mut expected_ids = vec![
        good.id.as_str().to_string(),
        CORRUPT_BODY_NOTE_ID.to_string(),
    ];
    expected_ids.sort();
    let listed_ids: Vec<String> = store
        .indexed_note_ids_including_unparseable()
        .iter()
        .map(|id| id.as_str().to_string())
        .collect();
    assert_eq!(listed_ids, expected_ids);
    assert_eq!(
        store.unparseable_note_paths(),
        vec!["no-frontmatter.md".to_string()]
    );
}

#[test]
fn indexed_ids_track_the_current_id_after_a_rename() {
    let (_dir, store) = temp_store();
    let mut note = write_saved_note(&store, "old title");
    note.id = note.id.with_regenerated_slug("new title");
    store.write_note(&note).unwrap();
    let listed = store.indexed_note_ids_including_unparseable();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].as_str(), note.id.as_str());
}

#[test]
fn own_note_writes_are_recognised_until_the_file_changes_externally() {
    let (_dir, store) = temp_store();
    let note = write_saved_note(&store, "watched");
    let relative = store.note_relative_path(&note.id).unwrap();
    let path = store.path_for(&note.id).unwrap();
    let written = fs::read(&path).unwrap();
    assert!(store.is_own_write(&relative, Some(&written)));
    assert_eq!(
        store.note_id_at_relative_path(&relative),
        Some(note.id.clone())
    );

    fs::write(&path, b"edited in another program").unwrap();
    let edited = fs::read(&path).unwrap();
    assert!(!store.is_own_write(&relative, Some(&edited)));
}

#[test]
fn slug_rename_and_delete_record_the_removed_path_as_own() {
    let (_dir, store) = temp_store();
    let mut note = write_saved_note(&store, "before rename");
    let old_relative = store.note_relative_path(&note.id).unwrap();
    note.id = NoteId::parse(&format!("note-after-rename-{}", note.id.ulid())).unwrap();
    store.write_note(&note).unwrap();
    let new_relative = store.note_relative_path(&note.id).unwrap();
    assert_ne!(old_relative, new_relative);
    assert!(store.is_own_write(&old_relative, None));

    store.delete_note(&note.id).unwrap();
    assert!(store.is_own_write(&new_relative, None));
}

#[test]
fn metadata_rewritten_on_open_is_recorded_as_an_own_write() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("book");
    crate::storage::Book::create(&root, "Legacy").unwrap();
    // A pre-book_id `_book.md` makes open persist the generated id.
    fs::write(layout::book_meta_path(&root), "---\nname: Legacy\n---\n").unwrap();

    let reopened = crate::storage::Book::open(&root).unwrap();
    let rewritten = fs::read(layout::book_meta_path(&root)).unwrap();
    assert!(reopened
        .store
        .is_own_write(layout::BOOK_META_FILE, Some(&rewritten)));
}
