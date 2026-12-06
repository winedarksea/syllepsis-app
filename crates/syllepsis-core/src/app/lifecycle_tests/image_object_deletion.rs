//! Immediate Picture/Drawing deletion refuses lifecycle-locked objects and never deletes an asset
//! file a fork still uses.

use super::*;
use crate::app::image_assets::{create_drawing_object, read_drawing_svg};

fn drawing_asset_path(book: &Book, drawing_id: &str) -> std::path::PathBuf {
    let note = book
        .store
        .read_note(&NoteId::parse(drawing_id).unwrap())
        .unwrap();
    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    book.root
        .join(registry.resolve(&note.asset.unwrap().uuid).unwrap())
}

#[test]
fn a_locked_drawing_is_not_deleted_immediately() {
    let (_d, book) = book();
    let drawing = create_drawing_object(&book, "sketch").unwrap();
    set_note_lock(&book, &drawing.id, LockMode::UnlockDelay).unwrap();
    let asset_path = drawing_asset_path(&book, &drawing.id);

    let error = delete_image_object_now(&book, &drawing.id).unwrap_err();

    assert!(matches!(error, CoreError::Locked(_)), "{error:?}");
    assert!(crate::app::commands::get_note(&book, &drawing.id).is_ok());
    assert!(asset_path.exists());
}

#[test]
fn deleting_a_forked_drawing_keeps_the_asset_the_fork_shares() {
    let (_d, book) = book();
    let drawing = create_drawing_object(&book, "sketch").unwrap();
    let fork = crate::app::commands::fork_note(&book, &drawing.id).unwrap();
    let asset_path = drawing_asset_path(&book, &drawing.id);

    delete_image_object_now(&book, &drawing.id).unwrap();

    assert!(crate::app::commands::get_note(&book, &drawing.id).is_err());
    assert!(asset_path.exists(), "the fork still uses this file");
    assert!(read_drawing_svg(&book, &fork.id).is_ok());

    // Deleting the last user removes the file.
    delete_image_object_now(&book, &fork.id).unwrap();
    assert!(!asset_path.exists());
}
