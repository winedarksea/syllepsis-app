//! [`BookPositionIndex`]: where each note sits in the book view, as a chapter path and an
//! ordinal, so overlap results can say "also in X (Ch. 2 › Kitchen)".
//!
//! The order is the book view's: notes removed from it (hidden, archived, trashed) are bridged over
//! with [`bridge_priors_over_removed_notes`] before the tree is built, so a successor of a removed
//! mid-chain note keeps its chapter instead of falling to the loose branches.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::{Category, Note};
use crate::sort::reading_order::{ReadingOrderStep, ReadingOrderWalk};
use crate::sort::tree::{bridge_priors_over_removed_notes, build};

/// A note's place in the book view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BookPosition {
    /// Heading texts from the top-level chapter down to the section holding the note; empty for a
    /// loose (sorted but unplaced) note. Hidden categories are left out of the path.
    pub chapter_path: Vec<String>,
    /// 0-based place of the note among all notes of the book view, in reading order.
    pub ordinal: usize,
}

#[derive(Debug, Default)]
pub struct BookPositionIndex {
    by_note_ulid: HashMap<String, BookPosition>,
}

impl BookPositionIndex {
    /// Positions for `book_view_notes` (the notes the book view shows), bridging over
    /// `removed_notes`. Unsorted notes have no position. `hides_category` names categories whose
    /// heading must not appear in a chapter path.
    pub fn build(
        mut book_view_notes: Vec<Note>,
        removed_notes: &[Note],
        categories: Vec<Category>,
        hides_category: impl Fn(&str) -> bool,
    ) -> BookPositionIndex {
        bridge_priors_over_removed_notes(&mut book_view_notes, removed_notes);
        let tree = build(book_view_notes, categories);
        let mut by_note_ulid = HashMap::new();
        let mut next_ordinal = 0;
        // Positions do not depend on list nesting; any cap gives the same order.
        let list_depth_cap = 1;
        ReadingOrderWalk::new(&hides_category, list_depth_cap, |step| {
            if let ReadingOrderStep::Note {
                node, chapter_path, ..
            } = step
            {
                by_note_ulid.insert(
                    node.note.id.ulid().to_string(),
                    BookPosition {
                        chapter_path: chapter_path.to_vec(),
                        ordinal: next_ordinal,
                    },
                );
                next_ordinal += 1;
            }
        })
        .whole_tree(&tree);
        BookPositionIndex { by_note_ulid }
    }

    pub fn position_of(&self, note_ulid: &str) -> Option<&BookPosition> {
        self.by_note_ulid.get(note_ulid)
    }

    pub fn len(&self) -> usize {
        self.by_note_ulid.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_note_ulid.is_empty()
    }
}

#[cfg(test)]
#[path = "tests_position_index.rs"]
mod tests;
