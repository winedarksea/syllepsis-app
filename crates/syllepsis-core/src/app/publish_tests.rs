//! Static-site publish: page modes, privacy withholding, manifest cleanup, feed/sitemap.

use super::*;
use crate::app::commands::{create_note, update_note_with_prior};
use crate::app::lifecycle::{
    set_category_private, set_note_exclude_from_publish, set_note_hidden, set_note_private,
};
use crate::config::PageMode;
use crate::model::{Category, ObjectType, PriorEdge};
use crate::publish::GITIGNORE_BLOCK_START;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Field Book").unwrap();
    (dir, book)
}

fn book_with_mode(mode: PageMode) -> (tempfile::TempDir, Book) {
    let (dir, mut book) = book();
    book.config.publish.page_mode = mode;
    (dir, book)
}

fn sorted_note(book: &Book, title: &str, body: &str, cats: &[&str]) -> String {
    let mut n = create_note(book, ObjectType::Note, title, None).unwrap();
    n.body = body.into();
    n.categories = cats.iter().map(|c| c.to_string()).collect();
    n.prior = Some(PriorEdge::starts_category(
        cats.first().copied().unwrap_or("intro"),
    ));
    n.sorted = true;
    update_note_with_prior(book, n).unwrap().id
}

#[test]
fn site_excludes_private_notes_and_private_categories() {
    let (dir, book) = book_with_mode(PageMode::Single);
    book.store.write_category(&Category::new("public")).unwrap();
    book.store.write_category(&Category::new("secret")).unwrap();
    sorted_note(&book, "Open", "public knowledge", &["public"]);
    let hidden = sorted_note(&book, "Hidden", "classified text", &["public"]);
    set_note_private(&book, &hidden, true).unwrap();
    sorted_note(&book, "Vaulted", "in a private category", &["secret"]);
    set_category_private(&book, "secret", true).unwrap();

    let out = dir.path().join("site");
    let report = publish_site(&book, &out, &|_, _| None).unwrap();

    assert_eq!(report.published_notes, 1);
    assert_eq!(report.excluded_private, 2);
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(html.contains("public knowledge"));
    assert!(!html.contains("classified text"));
    assert!(!html.contains("in a private category"));
    assert_eq!(report.withheld_notes.len(), 2);
}

#[test]
fn hidden_note_still_publishes_but_publish_excluded_note_does_not() {
    let (dir, book) = book_with_mode(PageMode::Single);
    book.store.write_category(&Category::new("public")).unwrap();
    sorted_note(&book, "Open", "public knowledge", &["public"]);
    // Hidden from the local UI, but not publish-excluded → still appears on the public site.
    let hidden = sorted_note(&book, "Tucked", "still public text", &["public"]);
    set_note_hidden(&book, &hidden, true).unwrap();
    // Publish-excluded but otherwise visible → withheld from the public site.
    let withheld = sorted_note(&book, "Withheld", "release-blocked text", &["public"]);
    set_note_exclude_from_publish(&book, &withheld, true).unwrap();

    let out = dir.path().join("site");
    let report = publish_site(&book, &out, &|_, _| None).unwrap();

    assert_eq!(report.published_notes, 2);
    assert_eq!(report.excluded_private, 1);
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(html.contains("public knowledge"));
    assert!(html.contains("still public text"));
    assert!(!html.contains("release-blocked text"));
}

#[test]
fn gitignore_lists_private_files_and_clears_when_unset() {
    let (_d, book) = book();
    book.store.write_category(&Category::new("secret")).unwrap();
    let n = sorted_note(&book, "Hidden", "x", &["public"]);
    set_note_private(&book, &n, true).unwrap();
    set_category_private(&book, "secret", true).unwrap();

    let report = refresh_private_gitignore(&book).unwrap();
    assert!(report.excluded_paths.iter().any(|p| p.ends_with(".md")));
    assert!(report
        .excluded_paths
        .contains(&"_categories/secret.md".to_string()));

    let gitignore = std::fs::read_to_string(book.root.join(".gitignore")).unwrap();
    assert!(gitignore.contains(GITIGNORE_BLOCK_START));
    // The original gitignore entries survive.
    assert!(gitignore.contains("_derived/"));

    // Un-privating everything clears the managed block.
    set_note_private(&book, &n, false).unwrap();
    set_category_private(&book, "secret", false).unwrap();
    refresh_private_gitignore(&book).unwrap();
    let gitignore = std::fs::read_to_string(book.root.join(".gitignore")).unwrap();
    assert!(!gitignore.contains(GITIGNORE_BLOCK_START));
}

#[test]
fn per_chapter_default_writes_chapter_pages_and_toc_index() {
    let (dir, book) = book(); // default page_mode is PerChapter
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    // Long enough that the chapter's TOC blurb (a 160-char excerpt) differs from the full body.
    let body = "How the stove works: ".to_string() + &"lights, burners, and knobs. ".repeat(10);
    sorted_note(&book, "Stove", &body, &["kitchen"]);

    let out = dir.path().join("site");
    let report = publish_site(&book, &out, &|_, _| None).unwrap();

    assert!(report
        .pages_written
        .contains(&"chapters/kitchen.html".to_string()));
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("chapters/kitchen.html"));
    assert!(index.contains("toc-blurb")); // a blurb, not the full note
    assert!(!index.contains(&body)); // full content lives only on the chapter page
    let chapter = std::fs::read_to_string(out.join("chapters/kitchen.html")).unwrap();
    assert!(chapter.contains("lights, burners, and knobs"));
}

#[test]
fn per_chapter_puts_loose_notes_on_index_page() {
    let (dir, book) = book();
    // A prior pointing at a note that doesn't exist never becomes a category page — it's a
    // detached branch, rendered loose on the index (see sort::tree's branch-building rules).
    let mut n = create_note(&book, ObjectType::Note, "Loose", None).unwrap();
    n.body = "an unplaced thought".into();
    n.prior = Some(PriorEdge::follows(
        crate::id::NoteId::generate("note", "ghost"),
        crate::model::PriorKind::NewParagraph,
    ));
    n.sorted = true;
    update_note_with_prior(&book, n).unwrap();

    let out = dir.path().join("site");
    let report = publish_site(&book, &out, &|_, _| None).unwrap();
    assert_eq!(
        report.pages_written,
        vec!["index.html".to_string(), "robots.txt".to_string()]
    );
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("an unplaced thought"));
}

#[test]
fn per_note_mode_writes_one_page_per_note_with_working_internal_link() {
    let (dir, book) = book_with_mode(PageMode::PerNote);
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    let target_id = sorted_note(&book, "Stove", "the stove", &["kitchen"]);
    let linker_body = format!("see [the stove](syllepsis://note/{target_id})");
    sorted_note(&book, "Oven", &linker_body, &["kitchen"]);

    let out = dir.path().join("site");
    let report = publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(report
        .pages_written
        .iter()
        .any(|p| p.starts_with("notes/") && p.ends_with(".html")));

    let oven_page = out.join(
        report
            .pages_written
            .iter()
            .find(|p| p.contains("oven"))
            .expect("oven page written"),
    );
    let html = std::fs::read_to_string(&oven_page).unwrap();
    // Not the shortest form (both pages share `notes/`), but a correct root-relative href.
    assert!(
        html.contains(&format!("href=\"../notes/{target_id}.html\"")),
        "got: {html}"
    );
}

#[test]
fn single_mode_rewrites_internal_links_and_drops_unresolved_ones() {
    let (dir, book) = book_with_mode(PageMode::Single);
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    let target_id = sorted_note(&book, "Stove", "the stove", &["kitchen"]);
    let secret_id = sorted_note(&book, "Secret", "hush", &["kitchen"]);
    set_note_exclude_from_publish(&book, &secret_id, true).unwrap();
    let linker_body = format!(
        "see [the stove](syllepsis://note/{target_id}) and [secret](syllepsis://note/{secret_id})"
    );
    sorted_note(&book, "Oven", &linker_body, &["kitchen"]);

    let out = dir.path().join("site");
    publish_site(&book, &out, &|_, _| None).unwrap();
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        html.contains(&format!("href=\"#{target_id}\"")),
        "got: {html}"
    );
    // The dropped link's target leaks nowhere, and neither does its label (often the title).
    assert!(!html.contains(&secret_id));
    assert!(html.contains(crate::publish::UNPUBLISHED_NOTE_LINK_PLACEHOLDER));
}

#[test]
fn note_body_opening_with_a_block_still_renders_as_that_block() {
    let (dir, book) = book_with_mode(PageMode::Single);
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    // Body opens with a sub-heading and a list — block constructs that a leading inline anchor
    // span would have swallowed into a plain paragraph.
    let body = "## Ingredients\n\n- flour\n- water";
    sorted_note(&book, "Bread", body, &["kitchen"]);

    let out = dir.path().join("site");
    publish_site(&book, &out, &|_, _| None).unwrap();
    let html = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        html.contains("Ingredients</h2>"),
        "sub-heading must render as a heading: {html}"
    );
    assert!(
        html.contains("<li>flour</li>"),
        "list must render as a list: {html}"
    );
}

#[test]
fn per_note_index_has_chapter_anchors_for_feed_links() {
    let (dir, mut book) = book_with_mode(PageMode::PerNote);
    book.config.publish.base_url = Some("https://example.com".to_string());
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    sorted_note(&book, "Stove", "the stove", &["kitchen"]);

    let out = dir.path().join("site");
    publish_site(&book, &out, &|_, _| None).unwrap();
    // The feed points at `index.html#cat-kitchen`; that anchor must exist on the index page.
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        index.contains("id=\"cat-kitchen\""),
        "index must carry the chapter anchor the feed links to: {index}"
    );
    let feed = std::fs::read_to_string(out.join("feed.xml")).unwrap();
    assert!(feed.contains("index.html#cat-kitchen"));
}

#[test]
fn manifest_cleanup_removes_pages_from_a_prior_mode_switch() {
    let (dir, mut book) = book_with_mode(PageMode::PerChapter);
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    sorted_note(&book, "Stove", "the stove", &["kitchen"]);

    let out = dir.path().join("site");
    let first = publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(out.join("chapters/kitchen.html").exists());
    assert!(first.stale_removed.is_empty());

    book.config.publish.page_mode = PageMode::Single;
    let second = publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(!out.join("chapters/kitchen.html").exists());
    assert!(!out.join("chapters").exists());
    assert!(second
        .stale_removed
        .contains(&"chapters/kitchen.html".to_string()));
}

#[test]
fn manifest_absent_deletes_nothing_and_rejects_traversal_paths() {
    let (dir, book) = book_with_mode(PageMode::Single);
    let out = dir.path().join("site");
    std::fs::create_dir_all(&out).unwrap();
    // A stray file that isn't tracked by any manifest must survive.
    std::fs::write(out.join("stray.html"), "keep me").unwrap();

    publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(out.join("stray.html").exists());

    // A manifest entry that tries to escape out_dir must never be deleted-through.
    let evil_manifest = Manifest {
        version: 1,
        files: vec!["../evil.html".to_string()],
    };
    std::fs::write(
        out.join(MANIFEST_FILE),
        serde_json::to_string(&evil_manifest).unwrap(),
    )
    .unwrap();
    let outside = dir.path().join("evil.html");
    std::fs::write(&outside, "do not delete").unwrap();
    publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(outside.exists());
}

#[test]
fn feed_and_sitemap_only_written_when_base_url_set() {
    let (dir, mut book) = book_with_mode(PageMode::PerChapter);
    book.store
        .write_category(&Category::new("kitchen"))
        .unwrap();
    sorted_note(&book, "Stove", "the stove", &["kitchen"]);
    let out = dir.path().join("site");

    publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(!out.join("feed.xml").exists());
    assert!(!out.join("sitemap.xml").exists());
    let robots = std::fs::read_to_string(out.join("robots.txt")).unwrap();
    assert!(!robots.contains("Sitemap:"));

    book.config.publish.base_url = Some("https://example.com".to_string());
    publish_site(&book, &out, &|_, _| None).unwrap();
    assert!(out.join("feed.xml").exists());
    assert!(out.join("sitemap.xml").exists());
    let robots = std::fs::read_to_string(out.join("robots.txt")).unwrap();
    assert!(robots.contains("Sitemap: https://example.com/sitemap.xml"));
}
