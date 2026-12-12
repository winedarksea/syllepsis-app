//! Book view keeps successors of a hidden/archived mid-chain note in place.

use super::*;
use crate::app::lifecycle::{set_note_archived, set_note_hidden};
use crate::model::PriorKind;

fn chained_note(book: &Book, title: &str, prior: PriorEdge) -> String {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = format!("{title}-BODY");
    note.prior = Some(prior);
    note.sorted = true;
    update_note_with_prior(book, note).unwrap().id
}

fn follows(id: &str) -> PriorEdge {
    PriorEdge::follows(NoteId::parse(id).unwrap(), PriorKind::NewParagraph)
}

fn position_of(view: &[RenderItem], body: &str) -> Option<usize> {
    view.iter()
        .position(|item| matches!(item, RenderItem::Note(n) if n.body == body))
}

fn assert_successors_stay_in_chapter(book: &Book) {
    let view = book_view(book).unwrap();
    assert!(position_of(&view, "middle-BODY").is_none());
    let last_at = position_of(&view, "last-BODY").unwrap();
    let tail_at = position_of(&view, "tail-BODY").unwrap();
    let later_at = position_of(&view, "later-BODY").unwrap();
    assert!(
        last_at < tail_at && tail_at < later_at,
        "successors moved: {view:?}"
    );
}

#[test]
fn hiding_or_archiving_mid_chain_note_keeps_successors_in_their_chapter() {
    let (_dir, book) = book();
    create_category(&book, Category::new("aaa")).unwrap();
    let first = chained_note(&book, "first", PriorEdge::starts_category("aaa"));
    let middle = chained_note(&book, "middle", follows(&first));
    let last = chained_note(&book, "last", follows(&middle));
    chained_note(&book, "tail", follows(&last));
    // Declared just before use: saves prune categories nothing references yet.
    create_category(&book, Category::new("zzz")).unwrap();
    chained_note(&book, "later", PriorEdge::starts_category("zzz"));
    assert!(book_view(&book)
        .unwrap()
        .iter()
        .any(|item| matches!(item, RenderItem::Heading { category, .. } if category == "zzz")));

    set_note_hidden(&book, &middle, true).unwrap();
    assert_successors_stay_in_chapter(&book);
    set_note_hidden(&book, &middle, false).unwrap();

    set_note_archived(&book, &middle, true).unwrap();
    assert_successors_stay_in_chapter(&book);
}
