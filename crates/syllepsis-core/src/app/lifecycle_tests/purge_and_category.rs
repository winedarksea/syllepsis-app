//! Purge must never delete shared or out-of-book images, survives absurd deletion delays, and a
//! category edit never replaces an unreadable category file with a blank one.

use super::*;
use crate::app::image_assets::import_tracked_asset;

/// A book nested one level inside the temp dir, so `assets/../../x` lands in the temp dir rather
/// than somewhere on the real filesystem.
fn nested_book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Test").unwrap();
    (dir, book)
}

fn import_png(book: &Book, scratch: &std::path::Path) -> String {
    let source = scratch.join("photo.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    import_tracked_asset(book, source.to_str().unwrap())
        .unwrap()
        .relative_path
}

fn set_body(book: &Book, id: &str, body: &str) {
    let mut note = book.store.read_note(&NoteId::parse(id).unwrap()).unwrap();
    note.body = body.to_string();
    book.save_note(&note).unwrap();
}

fn far_past_delay(book: &Book) -> DateTime<Utc> {
    Utc::now() + Duration::days(book.config.cleanup.deletion_delay_days as i64 + 1)
}

#[test]
fn purge_keeps_inline_image_still_referenced_by_a_fork() {
    let (dir, book) = nested_book();
    let image_path = import_png(&book, dir.path());
    let original = create_note(&book, ObjectType::Note, "original", None).unwrap();
    set_body(&book, &original.id, &format!("![photo]({image_path})"));
    let fork = book
        .fork_note(&NoteId::parse(&original.id).unwrap())
        .unwrap();

    request_deletion(&book, &original.id).unwrap();
    let purged = purge_expired(&book, far_past_delay(&book)).unwrap().purged;

    assert_eq!(purged, vec![original.id.clone()]);
    assert!(book.store.read_note(&fork.id).is_ok());
    assert!(
        book.root.join(&image_path).exists(),
        "the fork still embeds this image"
    );
    assert!(book.root.join(format!("{image_path}.uuid")).exists());
}

#[test]
fn purge_all_trash_keeps_inline_image_still_referenced_by_a_fork() {
    let (dir, book) = nested_book();
    let image_path = import_png(&book, dir.path());
    let original = create_note(&book, ObjectType::Note, "original", None).unwrap();
    set_body(&book, &original.id, &format!("![photo]({image_path})"));
    book.fork_note(&NoteId::parse(&original.id).unwrap())
        .unwrap();

    request_deletion(&book, &original.id).unwrap();
    assert_eq!(
        purge_all_trash(&book).unwrap().purged,
        vec![original.id.clone()]
    );
    assert!(book.root.join(&image_path).exists());
}

#[test]
fn purge_never_deletes_files_outside_the_book_named_by_an_inline_link() {
    let (dir, book) = nested_book();
    // `assets/` must exist for the OS to resolve `assets/../..` at all.
    import_png(&book, dir.path());
    let outside = dir.path().join("outside.png");
    std::fs::write(&outside, b"not the book's").unwrap();
    std::fs::write(dir.path().join("outside.png.uuid"), b"sidecar").unwrap();
    let hostile = create_note(&book, ObjectType::Note, "hostile", None).unwrap();
    set_body(&book, &hostile.id, "![x](assets/../../outside.png)");

    request_deletion(&book, &hostile.id).unwrap();
    purge_expired(&book, far_past_delay(&book)).unwrap();

    assert!(outside.exists(), "a file outside the book must survive");
    assert!(dir.path().join("outside.png.uuid").exists());
}

#[test]
fn overflowing_deletion_delay_never_purges_and_never_panics() {
    let (_d, mut book) = book();
    book.config.cleanup.deletion_delay_days = u32::MAX;
    let note = create_note(&book, ObjectType::Note, "kept forever", None).unwrap();
    request_deletion(&book, &note.id).unwrap();

    let far_future = Utc::now() + Duration::days(365 * 1000);
    assert!(purge_expired(&book, far_future).unwrap().purged.is_empty());
    assert!(purge_expired_now(&book).unwrap().purged.is_empty());

    let overview = policy_overview(&book).unwrap();
    assert_eq!(overview.pending_deletion.len(), 1);
    assert_eq!(
        overview.pending_deletion[0].purge_at,
        DateTime::<Utc>::MAX_UTC
    );
    // An explicit "empty trash" still works regardless of the delay.
    assert_eq!(purge_all_trash(&book).unwrap().purged, vec![note.id]);
}

#[test]
fn vanish_at_still_purges_when_the_deletion_delay_overflows() {
    let (_d, mut book) = book();
    book.config.cleanup.deletion_delay_days = u32::MAX;
    let note = create_note(&book, ObjectType::Note, "vanishing", None).unwrap();
    let mut stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    stored.metadata.lifecycle.vanish_at = Some(Utc::now() - Duration::hours(1));
    book.save_note(&stored).unwrap();

    assert_eq!(purge_expired_now(&book).unwrap().purged, vec![note.id]);
}

#[test]
fn unreadable_category_file_is_not_replaced_by_a_blank_category() {
    let (_d, book) = book();
    let mut garden = Category::new("garden".to_string());
    garden.parent = Some("outdoors".to_string());
    book.store.write_category(&garden).unwrap();
    let path = crate::storage::layout::categories_dir(&book.root).join("garden.md");
    let corrupt = "---\nname: garden\nparent: [unclosed\n---\n";
    std::fs::write(&path, corrupt).unwrap();

    assert!(set_category_hidden(&book, "garden", true).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), corrupt);
}

#[test]
fn editing_a_missing_category_creates_it() {
    let (_d, book) = book();
    set_category_hidden(&book, "brand-new", true).unwrap();
    assert!(book.store.read_category("brand-new").unwrap().hidden);
}
