//! Immediate Picture/Drawing deletion refuses lifecycle-locked objects and never deletes an asset
//! file a fork, or an unreadable commentary or world file, may still use.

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

/// Leaves `path` unparseable while it still mentions `reference`.
fn break_frontmatter_keeping(path: &std::path::Path, reference: &str) {
    std::fs::write(path, format!("---\nid: [broken\n---\n{reference}")).unwrap();
}

#[test]
fn deleting_a_drawing_keeps_the_asset_an_unparseable_world_may_use_as_backdrop() {
    let (_d, book) = book();
    let drawing = create_drawing_object(&book, "sketch").unwrap();
    let asset_path = drawing_asset_path(&book, &drawing.id);
    let asset_uuid = book
        .store
        .read_note(&NoteId::parse(&drawing.id).unwrap())
        .unwrap()
        .asset
        .unwrap()
        .uuid;
    book.store
        .write_world(&crate::model::World::image(
            "floor",
            "Floor",
            &asset_uuid,
            (3, 2),
        ))
        .unwrap();
    let world_path = crate::storage::layout::worlds_dir(&book.root).join("floor.md");
    break_frontmatter_keeping(&world_path, &asset_uuid);

    delete_image_object_now(&book, &drawing.id).unwrap();

    assert!(asset_path.exists(), "the unreadable world may use it");
}

#[test]
fn deleting_a_drawing_keeps_the_asset_an_unparseable_commentary_may_embed() {
    let (_d, book) = book();
    let drawing = create_drawing_object(&book, "sketch").unwrap();
    let asset_path = drawing_asset_path(&book, &drawing.id);
    let relative_path = asset_path
        .strip_prefix(&book.root)
        .unwrap()
        .to_str()
        .unwrap()
        .replace('\\', "/");
    let parent = book.new_note(ObjectType::Note, "parent").unwrap();
    let commentary = crate::app::commentary::create_commentary(
        &book,
        parent.id.as_str(),
        crate::model::CommentaryKind::Comment,
        &format!("see ![d]({relative_path})"),
    )
    .unwrap();
    // A clean scan first, as `Book::open` does, so no stale commentary issue guards the delete.
    book.read_all_commentary_notes().unwrap();
    let commentary_path = crate::storage::layout::commentary_dir(&book.root).join(
        crate::storage::layout::note_filename(&NoteId::parse(&commentary.id).unwrap()),
    );
    break_frontmatter_keeping(&commentary_path, &format!("see ![d]({relative_path})"));

    delete_image_object_now(&book, &drawing.id).unwrap();

    assert!(
        asset_path.exists(),
        "the unreadable commentary may embed it"
    );
}
