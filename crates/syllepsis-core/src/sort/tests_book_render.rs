//! Book-view rendering: flattening the sort tree and the markdown it produces.

use super::*;
use crate::model::{ObjectType, PriorEdge};

fn note(title: &str, body: &str) -> Note {
    let mut n = Note::new(ObjectType::Note, title, "syllepsis_001");
    n.body = body.into();
    n
}

#[test]
fn heading_precedes_section_notes() {
    let cat = Category::new("intro");
    let mut a = note("a", "First sentence.");
    a.prior = Some(PriorEdge::starts_category("intro"));
    let items = render(vec![a], vec![cat]);
    assert!(matches!(items[0], RenderItem::Heading { .. }));
    assert!(matches!(items[1], RenderItem::Note(_)));
    let md = to_markdown(&items);
    assert!(md.starts_with("## intro"));
    assert!(md.contains("First sentence."));
}

#[test]
fn pin_locked_note_body_is_blanked_in_render_and_markdown() {
    let cat = Category::new("diary");
    let mut a = note("a", "SECRET-PLAINTEXT-SENTINEL");
    a.summary = "secret summary".into();
    a.prior = Some(PriorEdge::starts_category("diary"));
    crate::pinlock::encrypt_note(
        &mut a,
        &crate::pinlock::BookKey::new([5u8; 32], "abcd1234".to_string()),
    )
    .unwrap();

    let items = render(vec![a], vec![cat]);
    let RenderItem::Note(rendered) = &items[1] else {
        panic!("expected a note render item");
    };
    assert!(rendered.pin_locked);
    assert!(rendered.summary.is_empty());
    assert!(rendered.body.is_empty());

    let md = to_markdown(&items);
    assert!(!md.contains("SECRET-PLAINTEXT-SENTINEL"));
}

#[test]
fn same_paragraph_joins_with_space() {
    let cat = Category::new("c");
    let mut a = note("a", "Hello");
    a.prior = Some(PriorEdge::starts_category("c"));
    let mut b = note("b", "world.");
    b.prior = Some(PriorEdge::follows(a.id.clone(), PriorKind::SameParagraph));
    let md = to_markdown(&render(vec![a, b], vec![cat]));
    assert!(md.contains("Hello world."), "got: {md}");
}

#[test]
fn bullets_group_and_nest() {
    let cat = Category::new("list");
    let mut head = note("head", "Items:");
    head.prior = Some(PriorEdge::starts_category("list"));
    let mut one = note("one", "first");
    one.prior = Some(PriorEdge::follows(head.id.clone(), PriorKind::BulletPoint));
    let mut sub = note("sub", "nested");
    sub.prior = Some(PriorEdge::follows(one.id.clone(), PriorKind::BulletPoint));
    let mut two = note("two", "second");
    two.prior = Some(PriorEdge::follows(head.id.clone(), PriorKind::BulletPoint));

    let items = render(vec![head, one, sub, two], vec![cat]);
    // Collect (content, depth) in render order. Sibling order within the same millisecond
    // is ulid-driven (not asserted here); the invariants are the depth *multiset* and that
    // the nested item directly follows its parent.
    let rendered: Vec<(String, u8)> = items
        .iter()
        .filter_map(|i| match i {
            RenderItem::Note(n) => Some((n.body.clone(), n.list_depth)),
            _ => None,
        })
        .collect();
    let mut depths: Vec<u8> = rendered.iter().map(|(_, d)| *d).collect();
    depths.sort_unstable();
    assert_eq!(depths, vec![0, 1, 1, 2]); // head(0), first(1), second(1), nested(2)

    // "nested" (depth 2) must immediately follow its parent "first" (depth 1).
    let nested_pos = rendered.iter().position(|(c, _)| c == "nested").unwrap();
    assert_eq!(rendered[nested_pos].1, 2);
    assert_eq!(rendered[nested_pos - 1].0, "first");

    let md = to_markdown(&items);
    assert!(md.contains("- first"));
    assert!(md.contains("  - nested"));
    assert!(md.contains("- second"));
}

#[test]
fn render_split_matches_render_when_concatenated() {
    let intro = Category::new("intro");
    let mut a = note("a", "First sentence.");
    a.prior = Some(PriorEdge::starts_category("intro"));
    let recipes = Category::new("recipes");
    let mut b = note("b", "Second sentence.");
    b.prior = Some(PriorEdge::starts_category("recipes"));
    // A branch: prior points at a note that doesn't exist, so it lands in `loose`.
    let mut c = note("c", "Loose sentence.");
    c.prior = Some(PriorEdge::follows(
        NoteId::generate("note", "ghost"),
        PriorKind::NewParagraph,
    ));

    let flat = render(
        vec![a.clone(), b.clone(), c.clone()],
        vec![intro.clone(), recipes.clone()],
    );
    let split = render_split(vec![a, b, c], vec![intro, recipes]);

    assert_eq!(split.chapters.len(), 2);
    let mut reconstructed: Vec<RenderItem> = split
        .chapters
        .iter()
        .flat_map(|c| c.items.clone())
        .collect();
    reconstructed.extend(split.loose.clone());
    assert_eq!(flat, reconstructed);
}

#[test]
fn render_split_skips_categories_with_no_publishable_notes() {
    let empty = Category::new("empty");
    let has_notes = Category::new("has-notes");
    let mut a = note("a", "content");
    a.prior = Some(PriorEdge::starts_category("has-notes"));

    let split = render_split(vec![a], vec![empty, has_notes]);
    assert_eq!(split.chapters.len(), 1);
    assert_eq!(split.chapters[0].category, "has-notes");
}

#[test]
fn render_split_keeps_nested_subcategory_in_parent_chapter() {
    let mut parent = Category::new("parent");
    parent.heading_level = 1;
    let mut child = Category::new("child");
    child.parent = Some("parent".to_string());
    child.heading_level = 2;
    let mut a = note("a", "parent content");
    a.prior = Some(PriorEdge::starts_category("parent"));
    let mut b = note("b", "child content");
    b.prior = Some(PriorEdge::starts_category("child"));

    let split = render_split(vec![a, b], vec![parent, child]);
    assert_eq!(split.chapters.len(), 1);
    let items = &split.chapters[0].items;
    // Parent heading, parent note, child heading, child note — all in one chapter.
    assert!(items
        .iter()
        .any(|i| matches!(i, RenderItem::Heading { category, .. } if category == "child")));
    assert!(items
        .iter()
        .any(|i| matches!(i, RenderItem::Note(n) if n.body == "child content")));
}

#[test]
fn render_split_with_no_categories_puts_sorted_notes_in_loose() {
    // No categories exist, so a note whose prior targets one becomes a branch (loose).
    let mut branch = note("solo", "text");
    branch.prior = Some(PriorEdge::starts_category("nonexistent"));
    let split = render_split(vec![branch], vec![]);
    assert!(split.chapters.is_empty());
    assert_eq!(split.loose.len(), 1);

    // A genuinely unsorted note (no prior) never enters the book view at all.
    let lonely = note("solo2", "text");
    let split = render_split(vec![lonely], vec![]);
    assert!(split.chapters.is_empty());
    assert!(split.loose.is_empty());
}

#[test]
fn to_markdown_anchored_marks_each_note_with_a_block_anchor() {
    let cat = Category::new("intro");
    let mut a = note("a", "Hello");
    a.prior = Some(PriorEdge::starts_category("intro"));
    let id = a.id.clone();
    let items = render(vec![a], vec![cat]);
    let md = to_markdown_anchored(&items);
    // A paragraph-starting note gets a block-level anchor on its own line so it never
    // suppresses a following block construct.
    assert!(md.contains(&format!("<div id=\"{}\"></div>", id.as_str())));
    // Plain to_markdown has no anchors.
    assert!(!to_markdown(&items).contains("id=\""));
}

#[test]
fn to_markdown_anchored_block_before_a_heading_body_keeps_the_heading() {
    // A note whose body opens with a heading must not be swallowed into a paragraph by its
    // anchor: the anchor is a block on its own line, so `## Section` stays a heading.
    let cat = Category::new("c");
    let mut a = note("a", "## Section\n\nbody");
    a.prior = Some(PriorEdge::starts_category("c"));
    let items = render(vec![a], vec![cat]);
    let md = to_markdown_anchored(&items);
    // The heading marker begins its own line (not glued onto an inline span).
    assert!(md.contains("</div>\n\n## Section"), "got: {md}");
}

#[test]
fn to_markdown_anchored_survives_same_paragraph_join() {
    let cat = Category::new("c");
    let mut a = note("a", "Hello");
    a.prior = Some(PriorEdge::starts_category("c"));
    let mut b = note("b", "world.");
    b.prior = Some(PriorEdge::follows(a.id.clone(), PriorKind::SameParagraph));
    let a_id = a.id.clone();
    let b_id = b.id.clone();
    let items = render(vec![a, b], vec![cat]);
    let md = to_markdown_anchored(&items);
    // The paragraph-starting note gets a block anchor; the same-paragraph continuation gets an
    // inline span so it can sit mid-paragraph without breaking it.
    assert!(md.contains(&format!("<div id=\"{}\"></div>", a_id.as_str())));
    assert!(md.contains(&format!("<span id=\"{}\"></span>world.", b_id.as_str())));
}
