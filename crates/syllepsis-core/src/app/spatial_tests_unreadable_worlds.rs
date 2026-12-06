//! A world file that fails to parse is skipped by `list_worlds`, so creating a world must never
//! reuse its id and overwrite the user's unreadable file.

use super::*;

const UNREADABLE_WORLD_BYTES: &str = "---\nid: [unclosed\ndisplay_name: Floor\n---\n";

fn book_with_unreadable_floor_world() -> (tempfile::TempDir, Book, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let worlds_dir = crate::storage::layout::worlds_dir(&book.root);
    std::fs::create_dir_all(&worlds_dir).unwrap();
    let floor_path = worlds_dir.join("floor.md");
    std::fs::write(&floor_path, UNREADABLE_WORLD_BYTES).unwrap();
    (dir, book, floor_path)
}

#[test]
fn creating_an_image_world_named_like_an_unreadable_world_file_keeps_that_file() {
    let (directory, book, floor_path) = book_with_unreadable_floor_world();
    let source = directory.path().join("floor.svg");
    std::fs::write(&source, r#"<svg viewBox="0 0 10 10"/>"#).unwrap();
    let image =
        crate::app::image_assets::import_image_object(&book, source.to_str().unwrap(), None)
            .unwrap();

    let world = create_image_world(
        &book,
        CreateImageWorldRequest {
            display_name: "Floor".into(),
            backdrop_asset_uuid: image.asset.unwrap().uuid,
        },
    )
    .unwrap();

    assert_ne!(world.id, "floor");
    assert_eq!(
        std::fs::read_to_string(&floor_path).unwrap(),
        UNREADABLE_WORLD_BYTES
    );
}

#[test]
fn create_world_refuses_to_overwrite_an_unreadable_world_file() {
    let (_directory, book, floor_path) = book_with_unreadable_floor_world();

    let result = create_world(&book, World::image("floor", "Floor", "uuid", (1, 1)));

    assert!(result.is_err());
    assert_eq!(
        std::fs::read_to_string(&floor_path).unwrap(),
        UNREADABLE_WORLD_BYTES
    );
}
