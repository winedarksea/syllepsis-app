//! Link labels, the display resolver's privacy gate, one reference rule for display, backlinks
//! and clicks, and the Book View export's note-reference pass.

use chrono::Utc;

use super::*;
use crate::app::commands::{
    create_note, export_markdown, render_note_markdown, update_note, update_note_with_prior,
};
use crate::app::lifecycle::set_category_hide_tagged_notes;
use crate::app::note_backlinks::note_backlinks;
use crate::model::encryption::EncryptionMeta;
use crate::model::{ObjectType, PriorEdge};
use crate::storage::NoteStore;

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

fn untitled_with_body(body: &str) -> Note {
    let mut note = Note::new(ObjectType::Note, "", "syllepsis_001");
    note.body = body.to_string();
    note
}

fn rendered(book: &Book, markdown: &str) -> String {
    render_note_markdown(book, None, Some(markdown), &|_, _| None).unwrap()
}

#[test]
fn borrowed_label_strips_markdown_and_skips_fence_lines_like_display_title() {
    assert_eq!(
        note_link_label(&untitled_with_body(
            "\n**Bold** start and [a link](x)\nmore"
        )),
        "Bold start and a link"
    );
    assert_eq!(
        note_link_label(&untitled_with_body("```python\nprint(1)\n```\nAfter")),
        "print(1)"
    );
    assert_eq!(
        note_link_label(&untitled_with_body("Answer: ||Paris||")),
        "Answer: …"
    );
    assert_eq!(
        note_link_label(&untitled_with_body("```\n```\n")),
        UNTITLED_NOTE_LINK_LABEL
    );
    let mut placeholder_titled = untitled_with_body("Real first line");
    placeholder_titled.title = "New Note".to_string();
    assert_eq!(note_link_label(&placeholder_titled), "Real first line");
}

#[test]
fn borrowed_label_is_cut_at_the_frontend_length() {
    let label = note_link_label(&untitled_with_body(&"x".repeat(200)));
    assert_eq!(label.chars().count(), BORROWED_LABEL_MAX_CHARS + 1);
    assert!(label.ends_with(BORROWED_LABEL_ELLIPSIS));
}

#[test]
fn links_to_notes_the_reader_cannot_see_never_borrow_their_body_text() {
    let (_dir, book) = book();
    let secret_line = "Met with the doctor about results";
    let mut trashed = book.new_note(ObjectType::Note, "").unwrap();
    trashed.body = secret_line.to_string();
    trashed.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now());
    book.save_note(&trashed).unwrap();
    let mut archived = book.new_note(ObjectType::Note, "").unwrap();
    archived.body = secret_line.to_string();
    archived.metadata.lifecycle.archived = true;
    book.save_note(&archived).unwrap();
    let mut locked = book.new_note(ObjectType::Note, "").unwrap();
    locked.body = secret_line.to_string();
    locked.encryption = Some(EncryptionMeta::new("key", "nonce", "nonce"));
    book.save_note(&locked).unwrap();
    let mut category_hidden = book.new_note(ObjectType::Note, "").unwrap();
    category_hidden.body = secret_line.to_string();
    category_hidden.categories = vec!["private".to_string()];
    book.save_note(&category_hidden).unwrap();
    let mut titled_hidden = book.new_note(ObjectType::Note, "Visit plan").unwrap();
    titled_hidden.body = secret_line.to_string();
    titled_hidden.categories = vec!["private".to_string()];
    book.save_note(&titled_hidden).unwrap();
    set_category_hide_tagged_notes(&book, "private", true).unwrap();
    let visible = saved_note(&book, "", secret_line);

    let html = rendered(
        &book,
        &format!(
            "@{} @{} @{} @{} @{} @{}",
            trashed.id.as_str(),
            archived.id.as_str(),
            locked.id.as_str(),
            category_hidden.id.as_str(),
            titled_hidden.id.as_str(),
            visible.id.as_str()
        ),
    );

    assert_eq!(html.matches(">(untitled)</a>").count(), 4, "{html}");
    assert!(html.contains(">Visit plan</a>"), "{html}");
    // Only the visible note lends its first line.
    assert_eq!(html.matches(secret_line).count(), 1, "{html}");
}

#[test]
fn uppercase_and_bare_ulid_links_resolve_alike_for_display_backlinks_and_clicks() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Mounting angle", "text");
    let uppercase_ref = format!("note-old-{}", target.id.ulid().to_ascii_uppercase());
    let bare_ref = target.id.ulid().to_string();
    saved_note(
        &book,
        "Uppercase linker",
        &format!("See [](syllepsis://note/{uppercase_ref})."),
    );
    saved_note(&book, "Bare linker", &format!("See @{bare_ref}."));

    let target_href = format!("href=\"syllepsis://note/{}\"", target.id.as_str());
    for markdown in [
        format!("[](syllepsis://note/{uppercase_ref})"),
        format!("[](syllepsis://note/{bare_ref})"),
        format!("@{}", target.id.ulid().to_ascii_uppercase()),
    ] {
        let html = rendered(&book, &markdown);
        assert!(html.contains(&target_href), "{markdown}: {html}");
        assert!(html.contains(">Mounting angle</a>"), "{markdown}: {html}");
    }
    let backlink_titles: Vec<String> = note_backlinks(&book, target.id.as_str())
        .unwrap()
        .into_iter()
        .map(|backlink| backlink.title)
        .collect();
    assert_eq!(backlink_titles, vec!["Bare linker", "Uppercase linker"]);
    for note_ref in [uppercase_ref.as_str(), bare_ref.as_str()] {
        assert_eq!(
            resolve_note_link_target(&book, note_ref).unwrap(),
            Some(target.id.clone()),
            "{note_ref}"
        );
    }
    assert_eq!(resolve_note_link_target(&book, "alice").unwrap(), None);
}

#[test]
fn book_view_export_titles_mentions_like_book_view() {
    let (_dir, book) = book();
    let target = saved_note(&book, "Mounting angle", "text");
    let mut chapter = create_note(&book, ObjectType::Note, "first", None).unwrap();
    chapter.body = format!(
        "See @{} and [gone](syllepsis://note/note-gone-01jh5k3q2x9y8w7v6t5s4r3q2z).",
        target.id.as_str()
    );
    chapter.prior = Some(PriorEdge::starts_category("intro"));
    chapter.sorted = true;
    update_note_with_prior(&book, chapter).unwrap();

    let manuscript = export_markdown(&book).unwrap();
    assert!(
        manuscript.contains(&format!(
            "See [Mounting angle](syllepsis://note/{}) and gone.",
            target.id.as_str()
        )),
        "{manuscript}"
    );
}
