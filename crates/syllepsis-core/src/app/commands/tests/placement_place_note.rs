//! `place_note`, its preview and `placement_targets`: the preview must match the Book View after
//! the commit, and nothing but the commit writes.

use super::placement_fixtures::*;
use super::*;
use crate::app::lifecycle::set_note_hidden;
use crate::model::{PriorKind, PriorRef};

fn after(id: &NoteId) -> PlacementTarget {
    PlacementTarget::AfterNote {
        after_id: id.clone(),
        join: PriorKind::NewParagraph,
    }
}

fn under(category: &str) -> PlacementTarget {
    PlacementTarget::UnderCategory {
        category: category.to_string(),
    }
}

fn titles(refs: &[PlacementNoteRef]) -> Vec<&str> {
    refs.iter().map(|r| r.title.as_str()).collect()
}

fn assert_preview_matches_book_view(book: &Book, preview: &PlacementPreview, title: &str) {
    let (before, after) = book_view_neighbours(book, title);
    assert_eq!(preview.previous.as_ref().map(|r| r.title.clone()), before);
    assert_eq!(preview.next.as_ref().map(|r| r.title.clone()), after);
}

#[test]
fn after_note_preview_agrees_with_the_book_view_after_place_note() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    note_at(&book, "C", follows(&b));
    let x = note_at(&book, "X", None);

    let preview = preview_note_placement(&book, &x, &after(&a), None).unwrap();
    assert_eq!(preview.refusal_reason, None);
    assert_eq!(preview.previous.as_ref().unwrap().title, "A");
    assert_eq!(preview.next.as_ref().unwrap().title, "B");
    assert_eq!(titles(&preview.newly_following), vec!["B"]);
    assert_eq!(preview.chapter_path, vec!["aaa".to_string()]);
    assert!(preview.shown_in_book_view);

    let placement = place_note(&book, &x, &after(&a), None).unwrap();
    assert_eq!(placement.saved_note_ids, vec![x.clone(), b.clone()]);
    assert_eq!(book_view_titles(&book), vec!["A", "X", "B", "C"]);
    assert_preview_matches_book_view(&book, &preview, "X");
}

#[test]
fn category_target_preview_agrees_with_the_book_view_after_place_note() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    note_at(&book, "P", opens("aaa"));
    chapter(&book, "bbb");
    let opener = note_at(&book, "Opener", opens("bbb"));
    note_at(&book, "Second", follows(&opener));
    let x = note_at(&book, "X", None);

    let preview = preview_note_placement(&book, &x, &under("bbb"), None).unwrap();
    assert_eq!(preview.refusal_reason, None);
    assert_eq!(preview.chapter_path, vec!["bbb".to_string()]);
    assert!(preview.newly_following.is_empty());

    place_note(&book, &x, &under("bbb"), None).unwrap();
    let placed = stored_note(&book, &x);
    assert_eq!(
        placed.prior.unwrap().target,
        PriorRef::Category("bbb".to_string())
    );
    assert!(
        placed.categories.is_empty(),
        "a heading target is not a tag"
    );
    assert_preview_matches_book_view(&book, &preview, "X");
}

#[test]
fn place_note_adds_the_category_and_the_preview_refuses_a_withheld_one() {
    use crate::app::lifecycle::set_category_hide_tagged_notes;
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let x = note_at(&book, "X", None);
    chapter(&book, "secret");
    set_category_hide_tagged_notes(&book, "secret", true).unwrap();

    let refused = preview_note_placement(&book, &x, &after(&a), Some("secret")).unwrap();
    assert!(refused.refusal_reason.is_some());
    assert!(place_note(&book, &x, &after(&a), Some("secret")).is_err());
    assert!(
        stored_note(&book, &x).prior.is_none(),
        "refused: nothing written"
    );

    let preview = preview_note_placement(&book, &x, &after(&a), Some("plumbing")).unwrap();
    assert_eq!(preview.refusal_reason, None);
    place_note(&book, &x, &after(&a), Some("plumbing")).unwrap();
    let placed = stored_note(&book, &x);
    assert_eq!(placed.categories, vec!["plumbing".to_string()]);
    assert!(placed.is_sorted());
    assert_preview_matches_book_view(&book, &preview, "X");
}

#[test]
fn preview_refuses_self_loops_not_in_book_and_hidden_anchors() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let c = note_at(&book, "C", follows(&b));
    let loose = note_at(&book, "Loose", None);
    let hidden = note_at(&book, "Hidden", follows(&c));
    set_note_hidden(&book, hidden.as_str(), true).unwrap();

    for (note, target) in [
        (&a, after(&a)),
        (&a, after(&c)),
        (&b, after(&loose)),
        (&b, after(&hidden)),
        (&b, under("missing")),
    ] {
        let preview = preview_note_placement(&book, note, &target, None).unwrap();
        assert!(preview.refusal_reason.is_some(), "{target:?}");
        assert!(
            place_note(&book, note, &target, None).is_err(),
            "{target:?}"
        );
    }
}

#[test]
fn previews_and_targets_never_write() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let x = note_at(&book, "X", None);
    let before = note_files_state(&book);

    preview_note_placement(&book, &x, &after(&a), Some("plumbing")).unwrap();
    preview_note_placement(&book, &x, &under("aaa"), None).unwrap();
    placement_targets(&book, &x).unwrap();
    preview_note_removal(&book, &b, RemovalScope::OnlyThisNote).unwrap();
    preview_note_removal(&book, &a, RemovalScope::ThisNoteAndFollowingInChapter).unwrap();

    assert_eq!(note_files_state(&book), before);
}

#[test]
fn placement_targets_exclude_the_notes_own_chain_and_notes_not_in_the_book() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let c = note_at(&book, "C", follows(&b));
    note_at(&book, "D", follows(&c));
    note_at(&book, "Loose", None);
    let hidden = note_at(&book, "Hidden", follows(&a));
    set_note_hidden(&book, hidden.as_str(), true).unwrap();

    let targets_for_c = placement_targets(&book, &c).unwrap();
    let target_titles: Vec<&str> = targets_for_c.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(
        target_titles,
        vec!["A", "B"],
        "book order, own chain C→D left out"
    );
    assert_eq!(targets_for_c[0].chapter_path, vec!["aaa".to_string()]);
    assert_eq!(targets_for_c[0].excerpt, "A body");

    let loose_titles: Vec<String> = placement_targets(&book, &a)
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert!(loose_titles.is_empty(), "A's chain is the whole book");
}

#[test]
fn moving_an_in_book_note_carries_its_successors_and_the_preview_says_where() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    note_at(&book, "C", follows(&b));
    chapter(&book, "bbb");
    let d = note_at(&book, "D", opens("bbb"));

    let preview = preview_note_placement(&book, &b, &after(&d), None).unwrap();
    place_note(&book, &b, &after(&d), None).unwrap();
    assert_eq!(book_view_titles(&book), vec!["A", "D", "B", "C"]);
    assert_eq!(preview.chapter_path, vec!["bbb".to_string()]);
    assert_preview_matches_book_view(&book, &preview, "B");
}

#[test]
fn a_hidden_note_preview_says_where_it_would_sit_and_that_it_is_not_shown() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    note_at(&book, "B", follows(&a));
    let x = note_at(&book, "X", None);
    set_note_hidden(&book, x.as_str(), true).unwrap();

    let preview = preview_note_placement(&book, &x, &after(&a), None).unwrap();
    assert!(!preview.shown_in_book_view);
    assert_eq!(preview.previous.unwrap().title, "A");
    assert_eq!(preview.next.unwrap().title, "B");

    place_note(&book, &x, &after(&a), None).unwrap();
    assert!(stored_note(&book, &x).is_sorted());
    assert_eq!(
        book_view_titles(&book),
        vec!["A", "B"],
        "hidden, so bridged over"
    );
}

#[test]
fn a_stale_editor_save_does_not_undo_a_placement() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let x = note_at(&book, "X", None);
    let mut stale_editor_copy = get_note(&book, x.as_str()).unwrap();

    place_note(&book, &x, &after(&a), None).unwrap();
    stale_editor_copy.body = "typed while placing".into();
    let saved = update_note(&book, stale_editor_copy).unwrap();

    assert_eq!(saved.body, "typed while placing");
    assert_eq!(
        stored_note(&book, &x).prior.unwrap().target,
        PriorRef::Note(a.clone())
    );
}
