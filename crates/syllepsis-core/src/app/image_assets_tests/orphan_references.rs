//! The orphan sweep must only delete assets it can prove are unreferenced: unparseable notes and
//! PIN-locked (ciphertext) bodies hide references, and inline links must never escape `assets/`.

use super::*;
use crate::app::commands::create_note;
use crate::id::NoteId;
use crate::model::World;

pub(super) fn import_png(book: &Book, scratch: &Path, name: &str) -> String {
    let source = scratch.join(name);
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    import_tracked_asset(book, source.to_str().unwrap())
        .unwrap()
        .relative_path
}

pub(super) fn note_with_body(book: &Book, title: &str, body: &str) -> Note {
    let dto = create_note(book, ObjectType::Note, title, None).unwrap();
    let mut note = book
        .store
        .read_note(&NoteId::parse(&dto.id).unwrap())
        .unwrap();
    note.body = body.to_string();
    book.save_note(&note).unwrap();
    note
}

pub(super) fn note_path(book: &Book, note: &Note) -> std::path::PathBuf {
    book.root
        .join(crate::storage::layout::note_filename(&note.id))
}

fn sweep_long_after_grace(book: &Book) {
    let far_future = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    delete_orphaned_assets_as_of(book, far_future).unwrap();
}

pub(super) fn book_key() -> crate::pinlock::BookKey {
    crate::pinlock::BookKey::new([7u8; 32], "test0001".to_string())
}

fn lock(book: &Book, note: &mut Note, recorded_refs: Option<Vec<String>>) {
    crate::pinlock::encrypt_note(note, &book_key()).unwrap();
    note.metadata.locked_asset_refs = recorded_refs;
    book.save_note(note).unwrap();
}

#[test]
fn sweep_keeps_assets_when_a_note_id_cannot_be_read() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let note = note_with_body(&book, "embeds", &format!("![p]({image})"));
    std::fs::write(
        note_path(&book, &note),
        format!("---\nid: not valid frontmatter [\n---\n![p]({image})"),
    )
    .unwrap();
    book.store.refresh().unwrap();

    sweep_long_after_grace(&book);
    assert!(
        book.root.join(&image).exists(),
        "unparseable note may embed it"
    );
}

#[test]
fn sweep_keeps_assets_when_a_note_body_fails_to_parse() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let note = note_with_body(&book, "embeds", &format!("![p]({image})"));
    let path = note_path(&book, &note);
    let content = std::fs::read_to_string(&path).unwrap();
    // The id stays readable (so the note is indexed) but `title` has the wrong type.
    std::fs::write(
        &path,
        content.replacen("title:", "title: [1, 2]\nold_title:", 1),
    )
    .unwrap();
    book.store.refresh().unwrap();
    assert!(
        book.store.read_note(&note.id).is_err(),
        "setup: note must not parse"
    );

    sweep_long_after_grace(&book);
    assert!(
        book.root.join(&image).exists(),
        "unparseable note may embed it"
    );
}

#[test]
fn sweep_skips_when_a_locked_note_has_no_recorded_refs() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let mut note = note_with_body(&book, "secret", &format!("![p]({image})"));
    lock(&book, &mut note, None);

    sweep_long_after_grace(&book);
    assert!(
        book.root.join(&image).exists(),
        "ciphertext hides the reference"
    );
}

#[test]
fn sweep_honours_a_locked_notes_recorded_refs() {
    let (directory, book) = book();
    let embedded = import_png(&book, directory.path(), "a.png");
    let orphan = import_png(&book, directory.path(), "b.png");
    let mut note = note_with_body(&book, "secret", &format!("![p]({embedded})"));
    lock(&book, &mut note, Some(vec![embedded.clone()]));

    sweep_long_after_grace(&book);
    assert!(book.root.join(&embedded).exists());
    assert!(
        !book.root.join(&orphan).exists(),
        "a true orphan is still swept"
    );
}

#[test]
fn sweep_keeps_inline_images_with_a_link_title() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    note_with_body(&book, "titled", &format!("![p]({image} \"Caption\")"));

    sweep_long_after_grace(&book);
    assert!(book.root.join(&image).exists());
}

#[test]
fn sweep_keeps_world_backdrops() {
    let (directory, book) = book();
    let source = directory.path().join("floor.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_tracked_asset(&book, source.to_str().unwrap()).unwrap();
    book.store
        .write_world(&World::image("floor", "Floor", &imported.uuid, (3, 2)))
        .unwrap();

    sweep_long_after_grace(&book);
    assert!(book.root.join(&imported.relative_path).exists());
}

#[test]
fn inline_asset_paths_reject_targets_that_escape_assets() {
    let body = "![a](assets/../../outside.png) ![b](assets//x.png) ![c](assets/ok.png \"t\") \
                ![d](assets/sub/../x.png) ![e](assets/fine.png)";
    assert_eq!(
        extract_inline_asset_paths(body),
        vec!["assets/ok.png".to_string(), "assets/fine.png".to_string()]
    );
}
