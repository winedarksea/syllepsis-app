//! Category deletion and auto-cleanup never trust a scan that skipped unparseable notes, and
//! tag extraction never runs over a PIN-locked note's ciphertext.

use super::*;

/// A note file whose frontmatter id cannot be read, so the scan skips it even though it uses
/// the `orphan` category.
fn write_unparseable_note_using_orphan_category(book: &Book) -> std::path::PathBuf {
    let path = book.root.join("broken.md");
    std::fs::write(
        &path,
        "---\nid: not-a-valid-id\ncategories: [orphan]\n---\nStill mine. #orphan\n",
    )
    .unwrap();
    book.store.refresh().unwrap();
    path
}

fn declared_category_names(book: &Book) -> Vec<String> {
    book.store
        .categories()
        .unwrap()
        .into_iter()
        .map(|category| category.name)
        .collect()
}

#[test]
fn delete_category_is_refused_while_a_note_cannot_be_parsed() {
    let (_dir, book) = book();
    create_category(&book, Category::new("orphan")).unwrap();
    let broken_path = write_unparseable_note_using_orphan_category(&book);

    let refused = delete_category(&book, "orphan");

    assert!(
        matches!(refused, Err(CoreError::InvalidBook(_))),
        "{refused:?}"
    );
    assert!(declared_category_names(&book).contains(&"orphan".to_string()));

    std::fs::remove_file(broken_path).unwrap();
    book.store.refresh().unwrap();
    delete_category(&book, "orphan").unwrap();
    assert!(!declared_category_names(&book).contains(&"orphan".to_string()));
}

#[test]
fn category_cleanup_keeps_a_bare_category_while_a_note_cannot_be_parsed() {
    let (_dir, book) = book();
    create_category(&book, Category::new("orphan")).unwrap();
    write_unparseable_note_using_orphan_category(&book);

    let mut other = create_note(&book, ObjectType::Note, "other", None).unwrap();
    other.body = "unrelated edit".into();
    update_note_with_prior(&book, other).unwrap();
    cleanup_unused_default_categories(&book).unwrap();

    assert!(declared_category_names(&book).contains(&"orphan".to_string()));
}

#[test]
fn category_cleanup_still_removes_unused_bare_categories_and_keeps_used_ones() {
    let (_dir, book) = book();
    create_category(&book, Category::new("unused")).unwrap();
    create_category(&book, Category::new("parent")).unwrap();
    let mut child = Category::new("child");
    child.parent = Some("parent".into());
    create_category(&book, child).unwrap();
    create_category(&book, Category::new("chapter")).unwrap();
    let mut placed = create_note(&book, ObjectType::Note, "placed", None).unwrap();
    placed.prior = Some(PriorEdge::starts_category("chapter"));
    placed.body = "tagged #used".into();
    update_note_with_prior(&book, placed).unwrap();
    // The save only added references, so it left cleanup to the open-time pass run here.
    cleanup_unused_default_categories(&book).unwrap();

    let names = declared_category_names(&book);
    assert!(!names.contains(&"unused".to_string()), "{names:?}");
    for kept in ["parent", "child", "chapter", "used"] {
        assert!(
            names.contains(&kept.to_string()),
            "{kept} missing from {names:?}"
        );
    }
}

#[test]
fn metadata_edit_of_a_pin_locked_note_keeps_its_body_tag_categories() {
    use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = create_note(&book, ObjectType::Note, "locked", None).unwrap();
    note.body = "private thought #secret".into();
    let note = update_note_with_prior(&book, note).unwrap();
    assert!(note.categories.contains(&"secret".to_string()));
    set_note_pin_locked(&book, &note.id, true, &key).unwrap();

    let mut blanked = get_note(&book, &note.id).unwrap();
    blanked.title = "renamed".into();
    let saved = update_note_with_prior(&book, blanked).unwrap();

    assert_eq!(saved.categories, vec!["secret".to_string()]);
}

/// A broken note added outside the app (git pull, file copy) after the last scan must still block
/// deletion: the category scan has to look at the disk, not the index built at open.
#[test]
fn delete_category_is_refused_for_a_broken_note_added_after_the_last_scan() {
    let (_dir, book) = book();
    create_category(&book, Category::new("orphan")).unwrap();
    std::fs::write(
        book.root.join("chapter-9.md"),
        "---\nid: <<<<<<< HEAD\ncategories: [orphan]\n---\nStill mine. #orphan\n",
    )
    .unwrap();

    let refused = delete_category(&book, "orphan");

    assert!(
        matches!(refused, Err(CoreError::InvalidBook(_))),
        "{refused:?}"
    );
    assert!(declared_category_names(&book).contains(&"orphan".to_string()));
}

#[test]
fn delete_category_is_not_blocked_by_an_unreadable_world_file() {
    let (_dir, book) = book();
    create_category(&book, Category::new("unused")).unwrap();
    let worlds_dir = crate::storage::layout::worlds_dir(&book.root);
    std::fs::create_dir_all(&worlds_dir).unwrap();
    std::fs::write(worlds_dir.join("broken.md"), "---\nid: [unclosed\n---\n").unwrap();
    book.store.refresh().unwrap();

    delete_category(&book, "unused").unwrap();

    assert!(!declared_category_names(&book).contains(&"unused".to_string()));
}
