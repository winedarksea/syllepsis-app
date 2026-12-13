//! Backlinks (links and legacy mentions, merges, gated sources, excerpts) and the titled note
//! links Read and Book View render.

use chrono::Utc;

use super::*;
use crate::app::commands::{
    create_note, merge_notes, render_note_markdown, update_note, MergeNotesRequest,
};
use crate::app::lifecycle::set_category_hide_tagged_notes;
use crate::model::encryption::EncryptionMeta;
use crate::model::{Note, ObjectType};
use crate::note_links::note_link_markdown;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Links").unwrap();
    (dir, book)
}

fn saved_note(book: &Book, title: &str, body: &str) -> Note {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    let saved_id = update_note(book, note).unwrap().id;
    book.store
        .read_note(&NoteId::parse(&saved_id).unwrap())
        .unwrap()
}

/// `note`'s id with its slug swapped for one from before a rename.
fn stale_slug_id(note: &Note) -> String {
    format!("note-old-title-{}", note.id.ulid())
}

fn backlink_titles(backlinks: &[NoteBacklink]) -> Vec<&str> {
    backlinks
        .iter()
        .map(|backlink| backlink.title.as_str())
        .collect()
}

#[test]
fn backlinks_count_note_links_and_legacy_mentions_under_any_slug() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Mounting angle", "the setup");
    saved_note(
        &book,
        "b trial 14",
        &format!(
            "Before. Moved the speaker, see {} for why.",
            note_link_markdown("the setup", &stale_slug_id(&target), Some("setup"))
        ),
    );
    saved_note(
        &book,
        "A trial 17",
        &format!("Same as @{} again.", target.id.as_str()),
    );
    saved_note(&book, "Unrelated", "No links here.");
    saved_note(&book, "Code only", &format!("`@{}`", target.id.as_str()));

    let backlinks = note_backlinks(&book, target.id.as_str()).unwrap();
    assert_eq!(
        backlink_titles(&backlinks),
        vec!["A trial 17", "b trial 14"]
    );
    assert_eq!(backlinks[0].excerpt, "Same as Mounting angle again.");
    assert_eq!(
        backlinks[1].excerpt,
        "Before. Moved the speaker, see the setup for why."
    );
}

#[test]
fn backlinks_skip_self_locked_trashed_and_category_hidden_sources() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Target", "");
    let mention = format!("@{}", target.id.as_str());
    let mut target_linking_itself = target.clone();
    target_linking_itself.body = mention.clone();
    book.save_note(&target_linking_itself).unwrap();
    let mut locked = book.new_note(ObjectType::Note, "Locked").unwrap();
    locked.body = mention.clone();
    locked.encryption = Some(EncryptionMeta::new("key", "nonce", "nonce"));
    book.save_note(&locked).unwrap();
    let mut trashed = book.new_note(ObjectType::Note, "Trashed").unwrap();
    trashed.body = mention.clone();
    trashed.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
    book.save_note(&trashed).unwrap();
    let mut category_hidden = book.new_note(ObjectType::Note, "Private").unwrap();
    category_hidden.body = mention.clone();
    category_hidden.categories = vec!["journal".to_string()];
    book.save_note(&category_hidden).unwrap();
    saved_note(&book, "Visible", &mention);
    set_category_hide_tagged_notes(&book, "journal", true).unwrap();

    let backlinks = note_backlinks(&book, target.id.as_str()).unwrap();
    assert_eq!(backlink_titles(&backlinks), vec!["Visible"]);
}

#[test]
fn a_link_to_a_merged_note_is_a_backlink_of_its_merge_target() {
    let (_dir, book) = book();
    let source = saved_note(&book, "Source", "source text");
    let target = saved_note(&book, "Target", "target text");
    saved_note(
        &book,
        "Linker",
        &note_link_markdown("old", source.id.as_str(), None),
    );
    merge_notes(
        &book,
        MergeNotesRequest {
            target_note_id: target.id.to_string(),
            source_note_ids: vec![source.id.to_string()],
        },
    )
    .unwrap();

    let backlinks = note_backlinks(&book, target.id.as_str()).unwrap();
    assert_eq!(backlink_titles(&backlinks), vec!["Linker"]);
    assert_eq!(backlinks[0].excerpt, "old");
}

#[test]
fn long_block_excerpt_is_cut_around_the_link_with_ellipses() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Target", "");
    let filler = "word ".repeat(40);
    saved_note(
        &book,
        "Long",
        &format!("{filler}@{} {filler}", target.id.as_str()),
    );

    let excerpt = &note_backlinks(&book, target.id.as_str()).unwrap()[0].excerpt;
    assert!(
        excerpt.starts_with('…') && excerpt.ends_with('…'),
        "{excerpt}"
    );
    assert!(excerpt.contains("word Target word"), "{excerpt}");
    assert!(
        excerpt.chars().count() <= BACKLINK_EXCERPT_MAX_CHARS + 2,
        "{excerpt}"
    );
}

#[test]
fn read_rendering_titles_resolvable_mentions_and_leaves_unresolvable_ones_as_text() {
    let (_dir, book) = book();
    let source = saved_note(&book, "Merged away", "text");
    let target = saved_note(&book, "Trial <14>", "text");
    let untitled = saved_note(&book, "", "## First line borrowed\nmore");
    merge_notes(
        &book,
        MergeNotesRequest {
            target_note_id: target.id.to_string(),
            source_note_ids: vec![source.id.to_string()],
        },
    )
    .unwrap();
    let missing = "note-gone-01jh5k3q2x9y8w7v6t5s4r3q2z";
    let markdown = format!(
        "See @{} and @{} and @{missing}. Also [old](syllepsis://note/{missing}) and @{}.",
        stale_slug_id(&target),
        source.id.as_str(),
        untitled.id.as_str()
    );

    let html = render_note_markdown(&book, None, Some(&markdown), &|_, _| None).unwrap();

    let target_href = format!("href=\"syllepsis://note/{}\"", target.id.as_str());
    assert_eq!(html.matches(&target_href).count(), 2, "{html}");
    assert!(html.contains(">Trial &lt;14&gt;</a>"), "{html}");
    assert!(html.contains(">First line borrowed</a>"), "{html}");
    assert!(html.contains(&format!("@{missing}")), "{html}");
    assert!(html.contains("Also old and"), "{html}");
    assert!(
        !html.contains(&format!("syllepsis://note/{missing}")),
        "{html}"
    );
}

#[test]
fn excerpt_masks_clozes_and_drops_comments() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Target", "");
    saved_note(
        &book,
        "Quiz",
        &format!(
            "Capital: ||Paris|capital|| %%private aside%% see @{}",
            target.id.as_str()
        ),
    );

    let excerpt = &note_backlinks(&book, target.id.as_str()).unwrap()[0].excerpt;
    assert_eq!(excerpt, "Capital: … see Target");
}

#[test]
fn a_mention_inside_another_links_text_is_not_a_backlink() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Target", "");
    saved_note(
        &book,
        "Web",
        &format!("[see @{}](https://example.com)", target.id.as_str()),
    );

    assert!(note_backlinks(&book, target.id.as_str())
        .unwrap()
        .is_empty());
}
