//! The book's notes in Book View reading order, computed from an in-memory snapshot so the
//! placement and removal previews can simulate a change and read the order it would produce.
//!
//! Same pipeline as `book_view::book_view_inputs` + `sort::render`: notes outside the `Active`
//! view are left out and bridged over, then the sort tree is walked in render order. Keeping one
//! pipeline is what makes a preview agree with the Book View after the commit.

use serde::{Deserialize, Serialize};

use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Category, Note, NoteVisibility};
use crate::search::CategoryPrivacyFlags;
use crate::sort::{bridge_priors_over_removed_notes, build, CategoryNode, NoteNode};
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
    let (mut shown, left_out): (Vec<Note>, Vec<Note>) = notes.iter().cloned().partition(|note| {
        also_show.is_some_and(|id| note.id.same_identity(id))
            || category_privacy.note_matches_visibility(note, NoteVisibility::Active)
    });
    bridge_priors_over_removed_notes(&mut shown, &left_out);
    let tree = build(shown, categories.to_vec());
    let mut walk = ReadingOrderWalk {
        entries: Vec::new(),
        category_privacy,
    };
    let mut chapter_path = Vec::new();
    for root in &tree.roots {
        walk.visit_category(root, &mut chapter_path);
    }
    walk.visit_notes(&tree.branches, &[], None);
    walk.entries
}

struct ReadingOrderWalk<'a> {
    entries: Vec<BookOrderEntry>,
    category_privacy: &'a CategoryPrivacyFlags,
}

impl ReadingOrderWalk<'_> {
    /// Same order as `book_render::flatten_category`: the section's own notes, then subsections.
    /// Recursion is bounded by category nesting depth, which is shallow.
    fn visit_category(&mut self, node: &CategoryNode, chapter_path: &mut Vec<String>) {
        let heading_shown = !self.category_privacy.hides_category(&node.category.name);
        if heading_shown {
            chapter_path.push(node.category.heading_text().to_string());
        }
        self.visit_notes(&node.notes, chapter_path, Some(&node.category.name));
        for child in &node.children {
            self.visit_category(child, chapter_path);
        }
        if heading_shown {
            chapter_path.pop();
        }
    }

    /// Depth-first preorder like `book_render::flatten_notes`; iterative because a chain can be
    /// thousands of notes long.
    fn visit_notes(
        &mut self,
        nodes: &[NoteNode],
        chapter_path: &[String],
        section_category: Option<&str>,
    ) {
        let mut pending: Vec<&NoteNode> = nodes.iter().rev().collect();
        while let Some(node) = pending.pop() {
            self.entries.push(BookOrderEntry {
                ulid: node.note.id.ulid().to_string(),
                chapter_path: chapter_path.to_vec(),
                section_category: section_category.map(str::to_string),
            });
            pending.extend(node.children.iter().rev());
        }
    }
}
