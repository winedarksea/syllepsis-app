//! Book cover emoji: validation, `_book.md` persistence, and its favicon in publish and export.

use super::*;
use crate::app::commands::{create_note, export_html, update_note};
use crate::app::publish::publish_site;
use crate::config::PageMode;
use crate::model::{Category, ObjectType, PriorEdge};
use crate::storage::{layout, NoteStore};

const ICON_LINK_START: &str = "<link rel=\"icon\" href=\"data:image/svg+xml,";

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Field Book").unwrap();
    (dir, book)
}

fn add_sorted_note(book: &Book) {
    book.store.write_category(&Category::new("intro")).unwrap();
    let mut note = create_note(book, ObjectType::Note, "First", None).unwrap();
    note.body = "hello".into();
    note.categories = vec!["intro".into()];
    note.prior = Some(PriorEdge::starts_category("intro"));
    note.sorted = true;
    update_note(book, note).unwrap();
}

fn published_html_pages(dir: &std::path::Path) -> Vec<String> {
    let mut pages = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            pages.extend(published_html_pages(&path));
        } else if path.extension().is_some_and(|ext| ext == "html") {
            pages.push(std::fs::read_to_string(path).unwrap());
        }
    }
    pages
}

#[test]
fn cover_round_trips_through_book_md() {
    let (_dir, mut book) = book();
    let saved = set_book_cover(&mut book, Some("  🌲 ".into())).unwrap();
    assert_eq!(saved.as_deref(), Some("🌲"));
    let raw = std::fs::read_to_string(layout::book_meta_path(&book.root)).unwrap();
    assert!(raw.contains("cover: 🌲"), "{raw}");

    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(reopened.metadata.cover.as_deref(), Some("🌲"));
    assert_eq!(displayable_book_cover(&reopened.metadata), Some("🌲"));
}

#[test]
fn blank_input_clears_the_cover() {
    let (_dir, mut book) = book();
    set_book_cover(&mut book, Some("🌲".into())).unwrap();
    assert_eq!(set_book_cover(&mut book, Some("   ".into())).unwrap(), None);
    assert_eq!(Book::open(&book.root).unwrap().metadata.cover, None);
    set_book_cover(&mut book, Some("🌲".into())).unwrap();
    assert_eq!(set_book_cover(&mut book, None).unwrap(), None);
    assert_eq!(Book::open(&book.root).unwrap().metadata.cover, None);
}

#[test]
fn long_or_path_like_values_are_rejected_and_nothing_is_saved() {
    let (_dir, mut book) = book();
    set_book_cover(&mut book, Some("🌲".into())).unwrap();
    // One grapheme past the byte cap: a base letter buried under combining marks.
    let over_byte_cap = format!("a{}", "\u{301}".repeat(BOOK_COVER_MAX_BYTES));
    for rejected in [
        "🌲🌲",
        "ab",
        over_byte_cap.as_str(),
        "cover.png",
        "assets/a",
        "a\u{7}",
    ] {
        assert!(
            set_book_cover(&mut book, Some(rejected.into())).is_err(),
            "{rejected}"
        );
    }
    assert_eq!(
        Book::open(&book.root).unwrap().metadata.cover.as_deref(),
        Some("🌲")
    );
}

#[test]
fn a_zwj_family_emoji_is_one_cover() {
    let (_dir, mut book) = book();
    // Man, woman, girl, boy joined by zero-width joiners: seven code points, one grapheme.
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
    assert_eq!(family.chars().count(), 7);
    let saved = set_book_cover(&mut book, Some(family.into())).unwrap();
    assert_eq!(saved.as_deref(), Some(family));
    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(displayable_book_cover(&reopened.metadata), Some(family));
    // A flag (two regional indicators) and a skin-toned emoji are single graphemes too.
    for single in ["\u{1F1EF}\u{1F1F5}", "\u{1F44D}\u{1F3FD}"] {
        assert!(is_displayable_book_cover(single), "{single}");
    }
}

#[test]
fn a_legacy_image_reference_is_kept_on_disk_but_not_displayed() {
    let (_dir, mut book) = book();
    book.metadata.cover = Some("assets/cover.png".into());
    book.save_metadata().unwrap();
    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(displayable_book_cover(&reopened.metadata), None);
    assert_eq!(reopened.metadata.cover.as_deref(), Some("assets/cover.png"));
}

#[test]
fn setting_the_cover_keeps_book_md_edits_made_since_open() {
    let (_dir, mut book) = book();
    let mut edited_elsewhere = book.metadata.clone();
    edited_elsewhere
        .author_aliases
        .insert("gh:123".into(), "Ada".into());
    edited_elsewhere.body = "A preface.".into();
    let serialized = crate::markdown::frontmatter::serialize_frontmatter_document(
        &edited_elsewhere,
        &edited_elsewhere.body,
    )
    .unwrap();
    std::fs::write(layout::book_meta_path(&book.root), serialized).unwrap();

    set_book_cover(&mut book, Some("🌲".into())).unwrap();

    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(reopened.metadata.cover.as_deref(), Some("🌲"));
    assert_eq!(
        reopened
            .metadata
            .author_aliases
            .get("gh:123")
            .map(String::as_str),
        Some("Ada")
    );
    assert!(reopened.metadata.body.contains("A preface."));
}

#[test]
fn publish_head_has_the_icon_link_only_when_a_cover_is_set() {
    for mode in [PageMode::Single, PageMode::PerChapter, PageMode::PerNote] {
        let (dir, mut book) = book();
        book.config.publish.page_mode = mode;
        add_sorted_note(&book);

        let without_cover = dir.path().join("plain");
        publish_site(&book, &without_cover, &|_, _| None).unwrap();
        for page in published_html_pages(&without_cover) {
            assert!(!page.contains("rel=\"icon\""), "{mode:?}: {page}");
        }

        set_book_cover(&mut book, Some("🌲".into())).unwrap();
        let with_cover = dir.path().join("covered");
        publish_site(&book, &with_cover, &|_, _| None).unwrap();
        let pages = published_html_pages(&with_cover);
        assert!(!pages.is_empty());
        for page in pages {
            assert!(page.contains(ICON_LINK_START), "{mode:?}: {page}");
            assert!(page.contains("%F0%9F%8C%B2"), "{mode:?}: {page}");
        }
    }
}

#[test]
fn export_html_includes_the_icon_only_when_a_cover_is_set() {
    let (_dir, mut book) = book();
    add_sorted_note(&book);
    assert!(!export_html(&book, &|_, _| None)
        .unwrap()
        .contains("rel=\"icon\""));

    set_book_cover(&mut book, Some("🌲".into())).unwrap();
    assert!(export_html(&book, &|_, _| None)
        .unwrap()
        .contains(ICON_LINK_START));
}

#[test]
fn a_hand_edited_odd_cover_never_reaches_published_html() {
    let (dir, mut book) = book();
    add_sorted_note(&book);
    book.metadata.cover = Some("\"><script>".into());
    let out = dir.path().join("site");
    publish_site(&book, &out, &|_, _| None).unwrap();
    for page in published_html_pages(&out) {
        assert!(!page.contains("<script>"), "{page}");
    }
}
