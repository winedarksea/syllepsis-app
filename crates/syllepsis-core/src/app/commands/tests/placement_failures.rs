//! Partial failures of `place_note` and `remove_note_from_book`: what is kept, what is rolled
//! back, and that every moved note is named.

use super::placement_fixtures::*;
use super::*;
use crate::app::commands::placement::place_note_saving_with;
use crate::app::commands::placement_removal::remove_note_from_book_saving_with;
use crate::model::{PriorKind, PriorRef};

/// A saver that fails every save of the note titled `failing_title`.
fn failing_for<'a>(
    book: &'a Book,
    failing_title: &'a str,
) -> impl FnMut(&Note) -> CoreResult<()> + 'a {
    move |note| {
        if note.title == failing_title {
            Err(CoreError::InvalidBook("disk full".to_string()))
        } else {
            book.save_note(note)
        }
    }
}

#[test]
fn place_note_keeps_the_placement_when_a_successor_cannot_move() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let x = note_at(&book, "X", None);
    let target = PlacementTarget::AfterNote {
        after_id: a.clone(),
        join: PriorKind::NewParagraph,
    };

    let placement = place_note_saving_with(
        &book,
        &x,
        &target,
        Some("plumbing"),
        failing_for(&book, "B"),
    )
    .unwrap();

    assert_eq!(placement.saved_note_ids, vec![x.clone()]);
    assert_eq!(placement.warnings().len(), 1, "{:?}", placement.warnings());
    assert!(placement.warnings()[0].contains("'B'"));
    let placed = stored_note(&book, &x);
    assert_eq!(placed.prior.unwrap().target, PriorRef::Note(a.clone()));
    assert_eq!(
        placed.categories,
        vec!["plumbing".to_string()],
        "tagged after placing"
    );
    assert_eq!(
        stored_note(&book, &b).prior.unwrap().target,
        PriorRef::Note(a)
    );
}

#[test]
fn place_note_writes_nothing_when_the_placed_note_cannot_be_saved() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    note_at(&book, "B", follows(&a));
    let x = note_at(&book, "X", None);
    let before = note_files_state(&book);
    let target = PlacementTarget::AfterNote {
        after_id: a,
        join: PriorKind::NewParagraph,
    };

    assert!(place_note_saving_with(
        &book,
        &x,
        &target,
        Some("plumbing"),
        failing_for(&book, "X")
    )
    .is_err());
    assert_eq!(note_files_state(&book), before);
}

#[test]
fn a_follower_that_cannot_re_attach_rolls_back_the_others_and_removes_nothing() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let c = note_at(&book, "C", follows(&b));
    let d = note_at(&book, "D", follows(&b));
    // The first re-attachment saves, the second fails; the first is then moved back.
    let mut saves = 0;
    let fail_second_save = |note: &Note| {
        saves += 1;
        if saves == 2 {
            Err(CoreError::InvalidBook("disk full".to_string()))
        } else {
            book.save_note(note)
        }
    };
    let removal =
        remove_note_from_book_saving_with(&book, &b, RemovalScope::OnlyThisNote, fail_second_save)
            .unwrap();

    assert!(removal.removed_note_ids.is_empty());
    assert_eq!(
        removal.saved_note_ids.len(),
        1,
        "one follower was written, then moved back"
    );
    assert!(
        removal.warnings[0].contains("'C'") || removal.warnings[0].contains("'D'"),
        "{:?}",
        removal.warnings
    );
    assert!(stored_note(&book, &b).is_sorted(), "nothing removed");
    for follower in [&c, &d] {
        assert_eq!(
            stored_note(&book, follower).prior.unwrap().target,
            PriorRef::Note(b.clone()),
            "moved back"
        );
    }
    assert_eq!(book_view_titles(&book), vec!["A", "B", "C", "D"]);
}

#[test]
fn a_note_that_cannot_leave_stops_the_removal_and_the_warning_names_what_moved() {
    let (_dir, book) = book();
    chapter(&book, "aaa");
    let a = note_at(&book, "A", opens("aaa"));
    let b = note_at(&book, "B", follows(&a));
    let c = note_at(&book, "C", follows(&b));
    note_at(&book, "D", follows(&c));

    // Removed last-to-first: D, then C fails, so B stays too.
    let removal = remove_note_from_book_saving_with(
        &book,
        &b,
        RemovalScope::ThisNoteAndFollowingInChapter,
        failing_for(&book, "C"),
    )
    .unwrap();

    assert_eq!(removal.warnings.len(), 1, "{:?}", removal.warnings);
    assert!(removal.warnings[0].contains("'C'"));
    assert!(removal.warnings[0].contains("Removed: 'D'"));
    assert_eq!(book_view_titles(&book), vec!["A", "B", "C"]);
    assert!(stored_note(&book, &b).is_sorted() && stored_note(&book, &c).is_sorted());
}
