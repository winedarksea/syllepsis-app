//! The book's notes in Book View reading order, computed from an in-memory snapshot so the
//! placement and removal previews can simulate a change and read the order it would produce.
//!
//! Same pipeline as the Book View: `notes_shown_in_book_view`, then the shared
//! `sort::ReadingOrderWalk` the renderer uses. One pipeline is what makes a preview agree with the
//! Book View after the commit.

use serde::{Deserialize, Serialize};

use super::book_view::notes_shown_in_book_view;
use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Category, Note, NoteVisibility};
use crate::search::CategoryPrivacyFlags;
use crate::sort::{build, ReadingOrderStep, ReadingOrderWalk};
use crate::storage::{Book, NoteStore};

/// A note named in a placement or removal preview: enough for the UI to label it. Titles are
/// never encrypted, so PIN-locked notes are labelled too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlacementNoteRef {
    pub id: String,
    pub title: String,
}

impl PlacementNoteRef {
    pub(crate) fn of(note: &Note) -> Self {
        PlacementNoteRef {
            id: note.id.to_string(),
            title: note.title.clone(),
        }
    }
}

/// Everything a placement or removal reads, from one scan.
pub(crate) struct PlacementSnapshot {
    pub notes: Vec<Note>,
    pub categories: Vec<Category>,
    pub category_privacy: CategoryPrivacyFlags,
    /// Note files the scan could not read; any of them may be a successor that is not moved.
    pub unreadable_note_count: usize,
}

impl PlacementSnapshot {
    pub(crate) fn read(book: &Book) -> CoreResult<Self> {
        let notes = book.store.read_all_notes()?;
        // Read right after the scan above, which refreshed it.
        let unreadable_note_count = book.store.unreadable_note_file_count();
        Ok(PlacementSnapshot {
            notes,
            categories: book.store.categories()?,
            category_privacy: category_privacy_flags(book)?,
            unreadable_note_count,
        })
    }

    pub(crate) fn note(&self, note_id: &NoteId) -> Option<&Note> {
        self.notes
            .iter()
            .find(|note| note.id.same_identity(note_id))
    }

    pub(crate) fn shows_in_book_view(&self, note: &Note) -> bool {
        self.category_privacy
            .note_matches_visibility(note, NoteVisibility::Active)
    }
}

/// One note of the Book View, in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BookOrderEntry {
    pub ulid: String,
    /// Shown chapter headings down to the note's section (hidden categories left out); empty for
    /// a loose branch note.
    pub chapter_path: Vec<String>,
    /// The category whose section holds the note (hidden or not); `None` for loose branch notes.
    pub section_category: Option<String>,
}

/// The Book View's notes in reading order. `also_show` keeps that one note in the order even when
/// the Book View would leave it out (hidden, archived, …), so a preview can say where a hidden note
/// would sit; every other note follows the Book View exactly.
pub(crate) fn book_reading_order(
    notes: &[Note],
    categories: &[Category],
    category_privacy: &CategoryPrivacyFlags,
    also_show: Option<&NoteId>,
) -> Vec<BookOrderEntry> {
    let shown = notes_shown_in_book_view(notes.to_vec(), category_privacy, also_show);
    let tree = build(shown, categories.to_vec());
    let mut entries = Vec::new();
    let hides_category = |name: &str| category_privacy.hides_category(name);
    // The order does not depend on list nesting; any cap gives the same entries.
    let list_depth_cap = 1;
    ReadingOrderWalk::new(&hides_category, list_depth_cap, |step| {
        if let ReadingOrderStep::Note {
            node,
            chapter_path,
            section_category,
            ..
        } = step
        {
            entries.push(BookOrderEntry {
                ulid: node.note.id.ulid().to_string(),
                chapter_path: chapter_path.to_vec(),
                section_category: section_category.map(str::to_string),
            });
        }
    })
    .whole_tree(&tree);
    entries
}
