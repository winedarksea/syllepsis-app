//! Publish privacy regressions: transitive exclusion (subcategories of an excluded category,
//! notes sitting inside an excluded chapter), mid-chain gaps that must not reorder the book,
//! unescaped category names, and unpublished-link placeholders.

use super::*;
use crate::app::commands::{create_note, update_note_with_prior};
use crate::app::lifecycle::{
    set_category_exclude_from_publish, set_note_archived, set_note_exclude_from_publish,
};
use crate::model::{Category, ObjectType, PriorEdge, PriorKind};

fn single_mode_book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path(), "Field Book").unwrap();
    book.config.publish.page_mode = PageMode::Single;
    (dir, book)
}

fn write_category(book: &Book, name: &str, parent: Option<&str>) {
    let mut category = Category::new(name);
    category.parent = parent.map(str::to_string);
    book.store.write_category(&category).unwrap();
}

/// Create a sorted note with an explicit prior edge and category tags; returns its id.
fn note_with_prior(
    book: &Book,
    title: &str,
    body: &str,
    cats: &[&str],
    prior: PriorEdge,
) -> String {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    note.categories = cats.iter().map(|c| c.to_string()).collect();
    note.prior = Some(prior);
    note.sorted = true;
    update_note_with_prior(book, note).unwrap().id
}

fn follows(id: &str) -> PriorEdge {
    PriorEdge::follows(
        crate::id::NoteId::parse(id).unwrap(),
        PriorKind::NewParagraph,
    )
}

fn publish_single_page(book: &Book, dir: &tempfile::TempDir) -> (PublishReport, String) {
    let out = dir.path().join("site");
    let report = publish_site(book, &out, &|_, _| None).unwrap();
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    (report, html)
}

#[test]
fn subcategory_of_publish_excluded_category_is_withheld() {
    let (dir, book) = single_mode_book();
    write_category(&book, "public", None);
    write_category(&book, "secret", None);
    write_category(&book, "secretsub", Some("secret"));
    note_with_prior(
        &book,
        "Open",
        "public knowledge",
        &["public"],
        PriorEdge::starts_category("public"),
    );
    note_with_prior(
        &book,
        "Nested",
        "NESTED-SECRET-SENTINEL",
        &["secretsub"],
        PriorEdge::starts_category("secretsub"),
    );
    set_category_exclude_from_publish(&book, "secret", true).unwrap();

    let (report, html) = publish_single_page(&book, &dir);
    assert!(html.contains("public knowledge"));
    assert!(!html.contains("NESTED-SECRET-SENTINEL"), "got: {html}");
    assert!(
        !html.contains("secretsub"),
        "subcategory heading leaked: {html}"
    );
    assert_eq!(report.published_notes, 1);

    let withheld = publish_withheld_set(&book, "publish").unwrap();
    assert!(withheld.category_names.contains("secretsub"));
    assert_eq!(withheld.note_ids.len(), 1);
}

#[test]
fn untagged_successor_inside_excluded_chapter_is_withheld() {
    let (dir, book) = single_mode_book();
    write_category(&book, "secret", None);
    let opener = note_with_prior(
        &book,
        "Opener",
        "OPENER-SENTINEL",
        &["secret"],
        PriorEdge::starts_category("secret"),
    );
    // Untagged, but positioned inside the excluded chapter's section.
    note_with_prior(
        &book,
        "Follower",
        "FOLLOWER-SENTINEL",
        &[],
        follows(&opener),
    );
    set_category_exclude_from_publish(&book, "secret", true).unwrap();

    let (report, html) = publish_single_page(&book, &dir);
    assert!(!html.contains("OPENER-SENTINEL"));
    assert!(!html.contains("FOLLOWER-SENTINEL"), "got: {html}");
    assert_eq!(report.published_notes, 0);
}

#[test]
fn successors_of_individually_excluded_note_reattach_in_place() {
    let (dir, book) = single_mode_book();
    write_category(&book, "aaa", None);
    write_category(&book, "zzz", None);
    let first = note_with_prior(
        &book,
        "First",
        "FIRST-TEXT",
        &["aaa"],
        PriorEdge::starts_category("aaa"),
    );
    let middle = note_with_prior(&book, "Middle", "MIDDLE-TEXT", &["aaa"], follows(&first));
    note_with_prior(&book, "Last", "LAST-TEXT", &["aaa"], follows(&middle));
    note_with_prior(
        &book,
        "Later",
        "LATER-CHAPTER-TEXT",
        &["zzz"],
        PriorEdge::starts_category("zzz"),
    );
    set_note_exclude_from_publish(&book, &middle, true).unwrap();

    let (report, html) = publish_single_page(&book, &dir);
    assert_eq!(report.published_notes, 3);
    assert!(!html.contains("MIDDLE-TEXT"));
    let first_at = html.find("FIRST-TEXT").unwrap();
    let last_at = html
        .find("LAST-TEXT")
        .expect("successor must still publish");
    let later_at = html.find("LATER-CHAPTER-TEXT").unwrap();
    assert!(
        first_at < last_at && last_at < later_at,
        "successor moved out of its chapter: {html}"
    );
}

#[test]
fn archived_mid_chain_note_keeps_successors_in_place() {
    let (dir, book) = single_mode_book();
    write_category(&book, "aaa", None);
    write_category(&book, "zzz", None);
    let first = note_with_prior(
        &book,
        "First",
        "FIRST-TEXT",
        &["aaa"],
        PriorEdge::starts_category("aaa"),
    );
    let middle = note_with_prior(&book, "Middle", "MIDDLE-TEXT", &["aaa"], follows(&first));
    note_with_prior(&book, "Last", "LAST-TEXT", &["aaa"], follows(&middle));
    note_with_prior(
        &book,
        "Later",
        "LATER-CHAPTER-TEXT",
        &["zzz"],
        PriorEdge::starts_category("zzz"),
    );
    set_note_archived(&book, &middle, true).unwrap();

    let (_report, html) = publish_single_page(&book, &dir);
    let last_at = html.find("LAST-TEXT").unwrap();
    let later_at = html.find("LATER-CHAPTER-TEXT").unwrap();
    assert!(
        last_at < later_at,
        "successor moved to the end of the book: {html}"
    );
}

#[test]
fn category_long_name_markup_is_rendered_as_text() {
    let (dir, book) = single_mode_book();
    let mut category = Category::new("kitchen");
    category.long_name = "<script>alert(1)</script> Kitchen".into();
    book.store.write_category(&category).unwrap();
    note_with_prior(
        &book,
        "Stove",
        "the stove",
        &["kitchen"],
        PriorEdge::starts_category("kitchen"),
    );

    let (_report, html) = publish_single_page(&book, &dir);
    assert!(!html.contains("<script>alert(1)</script>"), "got: {html}");
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt; Kitchen"),
        "got: {html}"
    );
}

#[test]
fn link_to_excluded_note_renders_placeholder_not_its_title() {
    let (dir, book) = single_mode_book();
    write_category(&book, "kitchen", None);
    let secret = note_with_prior(
        &book,
        "Secret",
        "hush",
        &["kitchen"],
        PriorEdge::starts_category("kitchen"),
    );
    set_note_exclude_from_publish(&book, &secret, true).unwrap();
    // Exactly what DrawingEditor writes, plus an autolink.
    let body = format!(
        "- [CONFIDENTIAL-TITLE](syllepsis://note/{secret})\n\nraw <syllepsis://note/{secret}>"
    );
    note_with_prior(
        &book,
        "Linker",
        &body,
        &["kitchen"],
        PriorEdge::starts_category("kitchen"),
    );

    let (_report, html) = publish_single_page(&book, &dir);
    assert!(!html.contains("CONFIDENTIAL-TITLE"), "got: {html}");
    assert!(!html.contains(&secret), "got: {html}");
    assert_eq!(
        html.matches(crate::publish::UNPUBLISHED_NOTE_LINK_PLACEHOLDER)
            .count(),
        2,
        "got: {html}"
    );
}
