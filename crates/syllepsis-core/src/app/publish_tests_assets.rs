//! Publish assets: published notes' inline images are copied and re-based per page; withheld and
//! PIN-locked notes' images are never copied; copied files are cleaned up like pages.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::lifecycle::set_note_exclude_from_publish;
use crate::model::{Category, ObjectType, PriorEdge};

const PUBLIC_IMAGE: &str = "assets/public.png";
const PRIVATE_IMAGE: &str = "assets/private.png";
const LOCKED_IMAGE: &str = "assets/locked.png";

fn book_with_images(mode: PageMode) -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path(), "Field Book").unwrap();
    book.config.publish.page_mode = mode;
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    std::fs::create_dir_all(book.root.join("assets")).unwrap();
    for image in [PUBLIC_IMAGE, PRIVATE_IMAGE, LOCKED_IMAGE] {
        std::fs::write(book.root.join(image), image.as_bytes()).unwrap();
    }
    (dir, book)
}

fn note_in_kitchen(book: &Book, title: &str, body: &str) -> Note {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    note.categories = vec!["kitchen".to_string()];
    note.prior = Some(PriorEdge::starts_category("kitchen"));
    note.sorted = true;
    let dto = update_note(book, note).unwrap();
    book.store
        .read_note(&crate::id::NoteId::parse(&dto.id).unwrap())
        .unwrap()
}

/// One public note, one publish-excluded note, and one PIN-locked note, each with its own image.
fn publish_three_notes(mode: PageMode) -> (tempfile::TempDir, Book, PublishReport) {
    let (dir, book) = book_with_images(mode);
    note_in_kitchen(&book, "Open", &format!("Look: ![stove]({PUBLIC_IMAGE})"));
    let private = note_in_kitchen(&book, "Secret", &format!("![safe]({PRIVATE_IMAGE})"));
    set_note_exclude_from_publish(&book, private.id.as_str(), true).unwrap();
    let mut locked = note_in_kitchen(&book, "Diary", &format!("![d]({LOCKED_IMAGE})"));
    crate::pinlock::encrypt_note(
        &mut locked,
        &crate::pinlock::BookKey::new([5u8; 32], "abcd1234".to_string()),
    )
    .unwrap();
    book.save_note(&locked).unwrap();

    let report = publish_site(&book, &dir.path().join("site"), &|_, _| None).unwrap();
    (dir, book, report)
}

#[test]
fn published_image_is_copied_and_private_and_locked_images_are_not() {
    let (dir, _book, report) = publish_three_notes(PageMode::Single);
    let out = dir.path().join("site");

    assert_eq!(
        std::fs::read(out.join(PUBLIC_IMAGE)).unwrap(),
        PUBLIC_IMAGE.as_bytes()
    );
    assert!(!out.join(PRIVATE_IMAGE).exists());
    assert!(!out.join(LOCKED_IMAGE).exists());
    assert!(report.pages_written.contains(&PUBLIC_IMAGE.to_string()));
    assert!(report.missing_assets.is_empty());

    // The single page sits at the site root, so the path is unchanged.
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(html.contains("src=\"assets/public.png\""), "got: {html}");
}

#[test]
fn chapter_and_note_pages_point_one_level_up_to_assets() {
    let (dir, _book, _report) = publish_three_notes(PageMode::PerChapter);
    let chapter = std::fs::read_to_string(dir.path().join("site/chapters/kitchen.html")).unwrap();
    assert!(
        chapter.contains("src=\"../assets/public.png\""),
        "got: {chapter}"
    );

    let (dir, _book, report) = publish_three_notes(PageMode::PerNote);
    let note_page = report
        .pages_written
        .iter()
        .find(|page| page.starts_with("notes/"))
        .unwrap();
    let html = std::fs::read_to_string(dir.path().join("site").join(note_page)).unwrap();
    assert!(html.contains("src=\"../assets/public.png\""), "got: {html}");
    assert!(!dir.path().join("site").join(PRIVATE_IMAGE).exists());
}

#[test]
fn image_no_longer_referenced_is_removed_by_stale_cleanup() {
    let (dir, book) = book_with_images(PageMode::Single);
    let mut note = note_in_kitchen(&book, "Open", &format!("![stove]({PUBLIC_IMAGE})"));
    let out = dir.path().join("site");
    publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(out.join(PUBLIC_IMAGE).exists());

    note.body = "no picture any more".into();
    book.save_note(&note).unwrap();
    let report = publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(!out.join(PUBLIC_IMAGE).exists());
    assert!(report.stale_removed.contains(&PUBLIC_IMAGE.to_string()));
    // The book's own copy is untouched.
    assert!(book.root.join(PUBLIC_IMAGE).exists());
}

#[test]
fn missing_image_is_reported_not_fatal() {
    let (dir, book) = book_with_images(PageMode::Single);
    note_in_kitchen(&book, "Open", "![gone](assets/never-imported.png)");
    let report = publish_site(&book, &dir.path().join("site"), &|_, _| None).unwrap();
    assert_eq!(report.missing_assets, vec!["assets/never-imported.png"]);
}

#[test]
fn publishing_into_the_book_folder_never_truncates_or_deletes_its_assets() {
    let (_dir, book) = book_with_images(PageMode::Single);
    let mut note = note_in_kitchen(&book, "Open", &format!("![stove]({PUBLIC_IMAGE})"));
    let book_root = book.root.clone();
    publish_site(&book, &book_root, &|_, _| None).unwrap();
    assert_eq!(
        std::fs::read(book_root.join(PUBLIC_IMAGE)).unwrap(),
        PUBLIC_IMAGE.as_bytes()
    );

    note.body = "no picture any more".into();
    book.save_note(&note).unwrap();
    publish_site(&book, &book_root, &|_, _| None).unwrap();
    assert!(book_root.join(PUBLIC_IMAGE).exists());
}
