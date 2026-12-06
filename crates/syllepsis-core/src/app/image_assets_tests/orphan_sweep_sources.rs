//! References the orphan sweep must see beyond the live note index: notes a sync pass moved to
//! `_derived/sync-trash` (still recoverable, so their images must survive), and commentary or
//! world files that broke after their last scan.

use super::orphan_references::{book_key, import_png, note_path, note_with_body};
use super::*;
use crate::app::commentary::create_commentary;
use crate::id::NoteId;
use crate::model::{CommentaryKind, World};
use crate::sync::move_to_sync_trash;

fn sweep_long_after_grace_reporting(book: &Book) -> OrphanAssetSweep {
    let far_future = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    delete_orphaned_assets_as_of(book, far_future).unwrap()
}

/// What a remote deletion does on this device: the note file moves into the sync trash.
fn move_note_to_sync_trash(book: &Book, note: &Note) {
    let relative = crate::storage::layout::note_filename(&note.id);
    move_to_sync_trash(
        &book.root,
        &note_path(book, note),
        &relative,
        chrono::Utc::now(),
    )
    .unwrap();
    book.store.refresh().unwrap();
}

#[test]
fn sweep_keeps_inline_images_of_a_note_in_the_sync_trash() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let orphan = import_png(&book, directory.path(), "b.png");
    let note = note_with_body(&book, "remotely deleted", &format!("![p]({image})"));
    move_note_to_sync_trash(&book, &note);

    let outcome = sweep_long_after_grace_reporting(&book);
    assert!(
        book.root.join(&image).exists(),
        "the sync-trashed note is recoverable and still embeds it: {outcome:?}"
    );
    assert!(
        !book.root.join(&orphan).exists(),
        "a true orphan is still swept when the sync trash parses"
    );
}

#[test]
fn sweep_keeps_the_asset_of_a_picture_note_in_the_sync_trash() {
    let (directory, book) = book();
    let source = directory.path().join("photo.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let picture = import_image_object(&book, source.to_str().unwrap(), None).unwrap();
    let picture_note = book
        .store
        .read_note(&NoteId::parse(&picture.id).unwrap())
        .unwrap();
    let uuid = picture.asset.unwrap().uuid;
    let registry = crate::sync::AssetRegistry::scan(&book.root).unwrap();
    let relative_path = registry.resolve(&uuid).unwrap().to_string();
    move_note_to_sync_trash(&book, &picture_note);

    sweep_long_after_grace_reporting(&book);
    assert!(book.root.join(relative_path).exists());
}

#[test]
fn sweep_keeps_recorded_refs_of_a_locked_note_in_the_sync_trash() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let mut note = note_with_body(&book, "secret", &format!("![p]({image})"));
    crate::pinlock::encrypt_note(&mut note, &book_key()).unwrap();
    note.metadata.locked_asset_refs = Some(vec![image.clone()]);
    book.save_note(&note).unwrap();
    move_note_to_sync_trash(&book, &note);

    sweep_long_after_grace_reporting(&book);
    assert!(book.root.join(&image).exists());
}

#[test]
fn sweep_skips_when_a_sync_trash_note_cannot_be_parsed() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let note = note_with_body(&book, "remotely deleted", &format!("![p]({image})"));
    std::fs::write(
        note_path(&book, &note),
        format!("---\nid: [broken\n---\n![p]({image})"),
    )
    .unwrap();
    move_note_to_sync_trash(&book, &note);

    let outcome = sweep_long_after_grace_reporting(&book);
    assert!(
        matches!(outcome, OrphanAssetSweep::Skipped { .. }),
        "{outcome:?}"
    );
    assert!(book.root.join(&image).exists());
}

#[test]
fn sweep_keeps_the_backdrop_of_a_world_in_the_sync_trash() {
    let (directory, book) = book();
    let source = directory.path().join("floor.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_tracked_asset(&book, source.to_str().unwrap()).unwrap();
    book.store
        .write_world(&World::image("floor", "Floor", &imported.uuid, (3, 2)))
        .unwrap();
    let world_path = crate::storage::layout::worlds_dir(&book.root).join("floor.md");
    move_to_sync_trash(
        &book.root,
        &world_path,
        "_worlds/floor.md",
        chrono::Utc::now(),
    )
    .unwrap();

    sweep_long_after_grace_reporting(&book);
    assert!(book.root.join(&imported.relative_path).exists());
}

#[test]
fn sweep_keeps_images_of_commentary_that_broke_after_the_last_commentary_scan() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let parent = note_with_body(&book, "parent", "no images here");
    let commentary = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Comment,
        &format!("see ![p]({image})"),
    )
    .unwrap();
    // A clean scan, as `Book::open` does, leaves no commentary issue recorded.
    book.read_all_commentary_notes().unwrap();
    assert!(book.store.load_issues().is_empty());
    let commentary_path = crate::storage::layout::commentary_dir(&book.root).join(
        crate::storage::layout::note_filename(&NoteId::parse(&commentary.id).unwrap()),
    );
    std::fs::write(
        &commentary_path,
        format!("---\nid: [broken\n---\nsee ![p]({image})"),
    )
    .unwrap();

    let outcome = sweep_long_after_grace_reporting(&book);
    assert!(
        book.root.join(&image).exists(),
        "the unreadable commentary may embed it: {outcome:?}"
    );
}

#[test]
fn sweep_keeps_backdrop_of_world_that_fails_to_parse() {
    let (directory, book) = book();
    let source = directory.path().join("floor.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported = import_tracked_asset(&book, source.to_str().unwrap()).unwrap();
    book.store
        .write_world(&World::image("floor", "Floor", &imported.uuid, (3, 2)))
        .unwrap();
    let world_path = crate::storage::layout::worlds_dir(&book.root).join("floor.md");
    // Still names the backdrop, but no longer parses: its reference is unknown, not absent.
    std::fs::write(
        &world_path,
        format!("---\nid: [broken\nbackdrop: {}\n---\n", imported.uuid),
    )
    .unwrap();

    let outcome = sweep_long_after_grace_reporting(&book);
    assert!(
        matches!(&outcome, OrphanAssetSweep::Skipped { reason } if reason.contains("_worlds/floor.md")),
        "{outcome:?}"
    );
    assert!(
        book.root.join(&imported.relative_path).exists(),
        "the unreadable world may use it as backdrop: {outcome:?}"
    );
}

#[test]
fn sweep_sees_a_note_file_that_appeared_after_the_last_index_scan() {
    let (directory, book) = book();
    let image = import_png(&book, directory.path(), "a.png");
    let note = note_with_body(&book, "arrives later", &format!("![p]({image})"));
    let path = note_path(&book, &note);
    let content = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    book.store.refresh().unwrap();
    // A sync peer or external editor writes the file while the index is stale.
    std::fs::write(&path, content).unwrap();

    sweep_long_after_grace_reporting(&book);
    assert!(book.root.join(&image).exists());
}
