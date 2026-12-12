//! `remove_note_from_book` and its preview: removed notes return to the Notebox, followers
//! re-attach, nothing else changes.

use super::placement_fixtures::*;
use super::*;
use crate::app::lifecycle::set_note_hidden;
use crate::model::{PriorKind, PriorRef};

fn titles(refs: &[PlacementNoteRef]) -> Vec<&str> {
    refs.iter().map(|r| r.title.as_str()).collect()
}

fn unsorted_titles(book: &Book) -> Vec<String> {
    let mut titles: Vec<String> = unsorted_notes(book)
        .unwrap()
        .into_iter()
        .map(|n| n.title)
        .collect();
    titles.sort();
    titles
}

#[test]
fn removing_only_this_note_bridges_its_followers_to_the_note_before_it() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let c = note_at(
        &book,
        "C",
        Some(PriorEdge::follows(b.clone(), PriorKind::BulletPoint)),
    );
    note_at(&book, "D", follows(&c));

    let preview = preview_note_removal(&book, &b, RemovalScope::OnlyThisNote).unwrap();
    assert_eq!(preview.refusal_reason, None);
    assert_eq!(titles(&preview.leaving_book), vec!["B"]);
    assert_eq!(preview.reattached.len(), 1);
    assert_eq!(preview.reattached[0].note.title, "C");
    assert_eq!(preview.reattached[0].now_after.as_ref().unwrap().title, "A");
    assert_eq!(preview.reattached[0].chapter_path, vec!["aaa".to_string()]);

    let removal = remove_note_from_book(&book, &b, RemovalScope::OnlyThisNote).unwrap();
    assert!(removal.warnings.is_empty(), "{:?}", removal.warnings);
    assert_eq!(removal.removed_note_ids, vec![b.to_string()]);
    assert_eq!(book_view_titles(&book), vec!["A", "C", "D"]);
    let moved = stored_note(&book, &c).prior.unwrap();
    assert_eq!(moved.target, PriorRef::Note(a.clone()));
    assert_eq!(moved.kind, PriorKind::BulletPoint, "keeps its own join");
    let removed = stored_note(&book, &b);
    assert!(removed.prior.is_none());
    assert_eq!(removed.body, "B body", "nothing is deleted");
    assert_eq!(unsorted_titles(&book), vec!["B"]);
}

#[test]
fn removing_a_chapter_opener_makes_its_follower_the_opener_and_keeps_categories() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let tagged_before = stored_note(&book, &a).categories;

    let preview = preview_note_removal(&book, &a, RemovalScope::OnlyThisNote).unwrap();
    assert_eq!(preview.reattached[0].note.title, "B");
    assert_eq!(preview.reattached[0].now_after, None);

    remove_note_from_book(&book, &a, RemovalScope::OnlyThisNote).unwrap();
    assert_eq!(
        stored_note(&book, &b).prior.unwrap().target,
        PriorRef::Category("aaa".to_string())
    );
    assert_eq!(stored_note(&book, &a).categories, tagged_before);
    assert_eq!(book_view_titles(&book), vec!["B"]);
}

#[test]
fn removing_with_following_takes_exactly_the_rest_of_the_section() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let c = note_at(&book, "C", follows(&b));
    let hidden = note_at(&book, "Hidden", follows(&c));
    set_note_hidden(&book, hidden.as_str(), true).unwrap();
    chapter(&book, "bbb");
    let d = note_at(&book, "D", opens("bbb"));
    note_at(&book, "E", follows(&d));

    let preview =
        preview_note_removal(&book, &b, RemovalScope::ThisNoteAndFollowingInChapter).unwrap();
    assert_eq!(preview.refusal_reason, None);
    assert_eq!(titles(&preview.leaving_book), vec!["B", "C"]);
    assert!(preview.reattached.is_empty());
    assert_eq!(preview.hidden_reattached_note_count, 1);

    let removal =
        remove_note_from_book(&book, &b, RemovalScope::ThisNoteAndFollowingInChapter).unwrap();
    assert!(removal.warnings.is_empty(), "{:?}", removal.warnings);
    assert_eq!(removal.removed_note_ids, vec![b.to_string(), c.to_string()]);
    assert_eq!(book_view_titles(&book), vec!["A", "D", "E"]);
    assert_eq!(unsorted_titles(&book), vec!["B", "C"]);
    // The hidden follower is not stranded behind a not-in-book note.
    assert_eq!(
        stored_note(&book, &hidden).prior.unwrap().target,
        PriorRef::Note(a.clone())
    );
}

#[test]
fn removal_preview_refuses_a_note_not_in_the_book() {
    let (_dir, book) = book();
    let loose = note_at(&book, "Loose", None);
    for scope in [
        RemovalScope::OnlyThisNote,
        RemovalScope::ThisNoteAndFollowingInChapter,
    ] {
        let preview = preview_note_removal(&book, &loose, scope).unwrap();
        assert!(preview.refusal_reason.is_some());
        assert!(remove_note_from_book(&book, &loose, scope).is_err());
    }
}

#[test]
fn removal_preview_agrees_with_the_book_view_after_the_removal() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    note_at(&book, "C", follows(&b));
    let hidden = note_at(&book, "Hidden", follows(&b));
    set_note_hidden(&book, hidden.as_str(), true).unwrap();

    let preview = preview_note_removal(&book, &b, RemovalScope::OnlyThisNote).unwrap();
    assert_eq!(preview.hidden_reattached_note_count, 1);
    remove_note_from_book(&book, &b, RemovalScope::OnlyThisNote).unwrap();

    assert_eq!(preview.reattached.len(), 1);
    let reattachment = &preview.reattached[0];
    let (before, _) = book_view_neighbours(&book, &reattachment.note.title);
    assert_eq!(
        reattachment.now_after.as_ref().map(|r| r.title.clone()),
        before
    );
    assert_eq!(reattachment.chapter_path, vec!["aaa".to_string()]);
    assert_eq!(
        stored_note(&book, &hidden).prior.unwrap().target,
        PriorRef::Note(a.clone()),
        "the counted hidden follower was re-attached too"
    );
}

#[test]
fn removing_with_following_leaves_subsections_in_the_book() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    note_at(&book, "B", follows(&a));
    let mut subsection = Category::new("sub");
    subsection.parent = Some("aaa".to_string());
    create_category(&book, subsection).unwrap();
    note_at(&book, "S", opens("sub"));
    assert_eq!(book_view_titles(&book), vec!["A", "B", "S"]);

    let preview =
        preview_note_removal(&book, &a, RemovalScope::ThisNoteAndFollowingInChapter).unwrap();
    assert_eq!(titles(&preview.leaving_book), vec!["A", "B"]);
    remove_note_from_book(&book, &a, RemovalScope::ThisNoteAndFollowingInChapter).unwrap();
    assert_eq!(book_view_titles(&book), vec!["S"]);
}
