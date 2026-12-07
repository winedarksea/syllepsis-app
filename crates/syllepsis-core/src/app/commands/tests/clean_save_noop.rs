//! A save that changes nothing is a no-op on disk: no timestamp bump, no rewrite, no sidecar
//! writes. The reader normalises CRLF, a BOM and the missing final newline, so the comparison is
//! against the parsed stored note, never raw bytes; a real title or body edit still writes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::save_path::{editor_save_of_locked_note, pin_locked_note_with_body};
use super::*;

const UNKNOWN_FRONTMATTER_LINE: &str = "x_future_key: kept by every save";

/// Every file under `root` with its bytes and mtime, to prove a save touched nothing at all.
fn snapshot_book_files(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                files.insert(path.clone(), (std::fs::read(&path).unwrap(), modified));
            }
        }
    }
    files
}

fn note_file_path(book: &Book, id: &str) -> PathBuf {
    book.root
        .join(layout::note_filename(&NoteId::parse(id).unwrap()))
}

/// A note written the way an external Windows editor would leave it: BOM, CRLF line endings, no
/// final newline, plus a frontmatter key this build does not know. Returns the reopened book (so
/// nothing is cached from the write) and the note id.
fn reopened_book_with_externally_edited_note(dir: &Path) -> (Book, String) {
    let book = Book::create(dir, "Test").unwrap();
    let mut dto = create_note(&book, ObjectType::Note, "Windows note", None).unwrap();
    dto.summary = "A short summary.".to_string();
    dto.body = "First paragraph #energy.\n\nSecond line\nthird line".to_string();
    let saved = update_note(&book, dto).unwrap();
    let path = note_file_path(&book, &saved.id);
    let lf_text = std::fs::read_to_string(&path).unwrap();
    let with_unknown_key =
        lf_text.replacen("---\n", &format!("---\n{UNKNOWN_FRONTMATTER_LINE}\n"), 1);
    let crlf_text = with_unknown_key
        .trim_end_matches('\n')
        .replace('\n', "\r\n");
    std::fs::write(&path, format!("\u{feff}{crlf_text}")).unwrap();
    drop(book);
    (Book::open(dir).unwrap(), saved.id)
}

#[test]
fn unchanged_save_of_a_crlf_bom_note_leaves_every_file_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let (book, id) = reopened_book_with_externally_edited_note(dir.path());
    let opened = get_note(&book, &id).unwrap();
    assert!(
        !opened.body.contains('\r'),
        "the reader normalises line endings"
    );
    let before = snapshot_book_files(&book.root);

    // As the editor sends it: the loaded DTO with the loaded body as its baseline.
    let mut editor_save = opened.clone();
    editor_save.baseline_body = Some(opened.body.clone());
    let returned = update_note(&book, editor_save).unwrap();

    assert_eq!(snapshot_book_files(&book.root), before);
    assert_eq!(
        returned.metadata.dates.updated, opened.metadata.dates.updated,
        "a no-op save must not bump the timestamp"
    );
    assert_eq!(returned.body, opened.body);
}

#[test]
fn changed_title_on_a_crlf_bom_note_still_writes_and_keeps_unknown_keys() {
    let dir = tempfile::tempdir().unwrap();
    let (book, id) = reopened_book_with_externally_edited_note(dir.path());
    let mut dto = get_note(&book, &id).unwrap();
    let opened_updated = dto.metadata.dates.updated;
    dto.title = "Renamed note".to_string();

    let returned = update_note(&book, dto).unwrap();

    let stored = book
        .store
        .read_note(&NoteId::parse(&returned.id).unwrap())
        .unwrap();
    assert_eq!(stored.title, "Renamed note");
    assert!(stored.metadata.dates.updated > opened_updated);
    let written = std::fs::read_to_string(note_file_path(&book, &returned.id)).unwrap();
    assert!(written.contains(UNKNOWN_FRONTMATTER_LINE), "{written}");
}

#[test]
fn changed_body_on_a_crlf_bom_note_still_writes() {
    let dir = tempfile::tempdir().unwrap();
    let (book, id) = reopened_book_with_externally_edited_note(dir.path());
    let path = note_file_path(&book, &id);
    let bytes_before = std::fs::read(&path).unwrap();
    let mut dto = get_note(&book, &id).unwrap();
    dto.baseline_body = Some(dto.body.clone());
    dto.body.push_str("\nan added line");

    update_note(&book, dto).unwrap();

    assert_ne!(std::fs::read(&path).unwrap(), bytes_before);
    let stored = book.store.read_note(&NoteId::parse(&id).unwrap()).unwrap();
    assert!(
        stored.body.ends_with("third line\nan added line"),
        "{}",
        stored.body
    );
}

#[test]
fn changed_flag_alone_still_writes() {
    let (_dir, book) = book();
    let saved = create_note(&book, ObjectType::Note, "Flagged", None).unwrap();
    let path = note_file_path(&book, &saved.id);
    let bytes_before = std::fs::read(&path).unwrap();
    let mut dto = get_note(&book, &saved.id).unwrap();
    dto.metadata.lifecycle.archived = !dto.metadata.lifecycle.archived;

    update_note(&book, dto).unwrap();

    assert_ne!(std::fs::read(&path).unwrap(), bytes_before);
}

#[test]
fn unchanged_save_of_a_pin_locked_note_is_a_no_op_with_or_without_the_key() {
    let (_dir, book) = book();
    let (id, key) = pin_locked_note_with_body(&book, "secret v1");
    let before = snapshot_book_files(&book.root);

    // Unlocked editor: the tauri boundary re-encrypts unchanged plaintext to the stored ciphertext.
    let unlocked_save = editor_save_of_locked_note(&book, &id, "secret v1", "secret v1", &key);
    update_note(&book, unlocked_save).unwrap();
    // Locked session: a blanked DTO, whose content core replaces with the stored ciphertext.
    update_note(&book, get_note(&book, &id).unwrap()).unwrap();

    assert_eq!(snapshot_book_files(&book.root), before);
}

#[test]
fn changed_summary_alone_still_writes() {
    let (_dir, book) = book();
    let saved = create_note(&book, ObjectType::Note, "Summarised", None).unwrap();
    let path = note_file_path(&book, &saved.id);
    let bytes_before = std::fs::read(&path).unwrap();
    let mut dto = get_note(&book, &saved.id).unwrap();
    dto.summary = "A new summary.".to_string();

    update_note(&book, dto).unwrap();

    assert_ne!(std::fs::read(&path).unwrap(), bytes_before);
    let stored = book
        .store
        .read_note(&NoteId::parse(&saved.id).unwrap())
        .unwrap();
    assert_eq!(stored.summary, "A new summary.");
}

#[test]
fn changed_categories_alone_still_write() {
    let (_dir, book) = book();
    let saved = create_note(&book, ObjectType::Note, "Categorised", None).unwrap();
    let path = note_file_path(&book, &saved.id);
    let bytes_before = std::fs::read(&path).unwrap();
    let mut dto = get_note(&book, &saved.id).unwrap();
    dto.categories.push("garden".to_string());

    update_note(&book, dto).unwrap();

    assert_ne!(std::fs::read(&path).unwrap(), bytes_before);
    let stored = book
        .store
        .read_note(&NoteId::parse(&saved.id).unwrap())
        .unwrap();
    assert!(stored.categories.contains(&"garden".to_string()));
}

/// An external editor added a body `#tag` without touching the category array. The editor's
/// save carries the same body, but folding the tag in changes the categories, so it must write.
#[test]
fn body_tag_missing_from_categories_makes_an_otherwise_clean_save_write() {
    let (_dir, book) = book();
    let mut dto = create_note(&book, ObjectType::Note, "Tagged", None).unwrap();
    dto.body = "plain body".to_string();
    let saved = update_note(&book, dto).unwrap();
    let path = note_file_path(&book, &saved.id);
    let on_disk = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, on_disk.replace("plain body", "plain body #orchard")).unwrap();
    let bytes_before = std::fs::read(&path).unwrap();
    let opened = get_note(&book, &saved.id).unwrap();
    assert!(!opened.categories.contains(&"orchard".to_string()));

    let mut editor_save = opened.clone();
    editor_save.baseline_body = Some(opened.body.clone());
    update_note(&book, editor_save).unwrap();

    assert_ne!(std::fs::read(&path).unwrap(), bytes_before);
    let stored = book
        .store
        .read_note(&NoteId::parse(&saved.id).unwrap())
        .unwrap();
    assert!(stored.categories.contains(&"orchard".to_string()));
    assert_eq!(stored.body, "plain body #orchard");
}
