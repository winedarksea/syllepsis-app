//! Picture and Drawing notes keep their image in `note.asset`, not the body; publish and the
//! single-file export still show it, and a withheld object publishes nothing.

use super::*;
use crate::app::commands::{export_html, update_note_with_prior};
use crate::app::image_assets::import_image_object;
use crate::app::lifecycle::set_note_exclude_from_publish;
use crate::model::{Category, PriorEdge};

fn book_with_kitchen() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Field Book").unwrap();
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    (dir, book)
}

/// Import a PNG as a Picture note, place it in `kitchen`, and return (note id, asset path).
fn picture_in_kitchen(dir: &tempfile::TempDir, book: &Book, title: &str) -> (String, String) {
    let source = dir.path().join(format!("{title}.png"));
    image::RgbImage::new(2, 2).save(&source).unwrap();
    let mut picture = import_image_object(book, source.to_str().unwrap(), Some(title)).unwrap();
    picture.categories = vec!["kitchen".to_string()];
    picture.prior = Some(PriorEdge::starts_category("kitchen"));
    picture.sorted = true;
    let picture = update_note_with_prior(book, picture).unwrap();
    let uuid = &picture.asset.as_ref().expect("picture asset").uuid;
    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    let asset_path = registry.resolve(uuid).unwrap().to_string();
    (picture.id, asset_path)
}

#[test]
fn site_publish_copies_a_picture_notes_asset_and_renders_an_img() {
    let (dir, mut book) = book_with_kitchen();
    book.config.publish.page_mode = PageMode::Single;
    let (_id, asset_path) = picture_in_kitchen(&dir, &book, "Stove");
    let out = dir.path().join("site");

    let report = publish_site(&book, &out, &|_, _| None).unwrap();

    assert!(out.join(&asset_path).is_file(), "{report:?}");
    assert!(report.pages_written.contains(&asset_path));
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        html.contains(&format!("src=\"{asset_path}\" alt=\"Stove\"")),
        "{html}"
    );
}

#[test]
fn a_withheld_picture_note_publishes_nothing() {
    let (dir, mut book) = book_with_kitchen();
    book.config.publish.page_mode = PageMode::Single;
    let (id, asset_path) = picture_in_kitchen(&dir, &book, "Secret");
    set_note_exclude_from_publish(&book, &id, true).unwrap();
    let out = dir.path().join("site");

    let report = publish_site(&book, &out, &|_, _| None).unwrap();

    assert!(!out.join(&asset_path).exists());
    assert!(!report.pages_written.contains(&asset_path));
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(!html.contains("<img"), "{html}");
}

#[test]
fn single_file_export_inlines_a_picture_notes_image() {
    let (dir, book) = book_with_kitchen();
    picture_in_kitchen(&dir, &book, "Stove");

    let html = export_html(&book, &|_, _| None).unwrap();

    assert!(html.contains("src=\"data:image/png;base64,"), "{html}");
}

#[test]
fn markdown_export_adds_no_dangling_asset_link_for_a_picture_note() {
    let (dir, book) = book_with_kitchen();
    let (_id, asset_path) = picture_in_kitchen(&dir, &book, "Stove");

    let markdown = crate::app::commands::export_markdown(&book).unwrap();

    assert!(!markdown.contains(&asset_path), "{markdown}");
}
