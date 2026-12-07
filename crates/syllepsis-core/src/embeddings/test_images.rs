//! Test helper: a book with a real Picture note backed by a tracked asset.

use std::path::PathBuf;

use crate::id::NoteId;
use crate::model::Note;
use crate::storage::{Book, NoteStore};

/// Import a `width × height` PNG of one `colour` as a Picture note; returns the note and the
/// asset's path in the book.
pub(crate) fn picture_note(
    book: &Book,
    colour: [u8; 3],
    width: u32,
    height: u32,
) -> (Note, PathBuf) {
    let source = tempfile::Builder::new().suffix(".png").tempfile().unwrap();
    image::RgbImage::from_pixel(width, height, image::Rgb(colour))
        .save_with_format(source.path(), image::ImageFormat::Png)
        .unwrap();
    let dto =
        crate::app::image_assets::import_image_object(book, source.path().to_str().unwrap(), None)
            .unwrap();
    let note = book
        .store
        .read_note(&NoteId::parse(&dto.id).unwrap())
        .unwrap();
    let uuid = &note.asset.as_ref().unwrap().uuid;
    let relative = crate::sync::AssetRegistry::scan(&book.root)
        .unwrap()
        .resolve(uuid)
        .unwrap()
        .to_string();
    (note, book.root.join(relative))
}

/// Overwrite an asset with a different image, moving its mtime so caches see the change.
pub(crate) fn replace_picture(path: &std::path::Path, colour: [u8; 3]) {
    image::RgbImage::from_pixel(8, 8, image::Rgb(colour))
        .save_with_format(path, image::ImageFormat::Png)
        .unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(later)
        .unwrap();
}
