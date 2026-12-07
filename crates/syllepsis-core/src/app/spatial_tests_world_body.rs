//! A world's markdown body is backend-owned: the API never carries it, so an app-level overwrite
//! keeps the stored body the way `create_category` keeps a category's.

use super::*;

#[test]
fn overwriting_a_world_through_the_app_keeps_the_stored_body() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    let mut stored = World::image("firstfloor", "First Floor", "drawing-1", (1000, 800));
    stored.body = "Kitchen is on the north side.".into();
    book.store.write_world(&stored).unwrap();

    // A client-rebuilt world arrives with an empty body (the DTO does not carry one).
    let renamed = World::image("firstfloor", "Ground Floor", "drawing-1", (1000, 800));
    create_world(&book, renamed).unwrap();

    let after = book.store.read_world("firstfloor").unwrap();
    assert_eq!(after.display_name, "Ground Floor");
    assert_eq!(after.body, "Kitchen is on the north side.");
}

#[test]
fn creating_a_world_with_no_stored_file_writes_an_empty_body() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();

    create_world(
        &book,
        World::image("basement", "Basement", "drawing-2", (640, 480)),
    )
    .unwrap();

    assert_eq!(book.store.read_world("basement").unwrap().body, "");
}
