//! [`BookPositionIndex`]: where each note sits in the book view, as a chapter path and an
//! ordinal, so overlap results can say "also in X (Ch. 2 › Kitchen)".
//!
//! The order is the book view's: notes removed from it (hidden, archived, trashed) are bridged over
//! with [`bridge_priors_over_removed_notes`] before the tree is built, so a successor of a removed
//! mid-chain note keeps its chapter instead of falling to the loose branches.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::{Category, Note};
use crate::sort::tree::{bridge_priors_over_removed_notes, build, CategoryNode, NoteNode};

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
        let mut walk = PositionWalk {
            by_note_ulid: HashMap::new(),
            next_ordinal: 0,
            hides_category: &hides_category,
        };
        let mut chapter_path = Vec::new();
        for root in &tree.roots {
            walk.visit_category(root, &mut chapter_path);
        }
        walk.visit_notes(&tree.branches, &[]);
        BookPositionIndex {
            by_note_ulid: walk.by_note_ulid,
        }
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

struct PositionWalk<'a> {
    by_note_ulid: HashMap<String, BookPosition>,
    next_ordinal: usize,
    hides_category: &'a dyn Fn(&str) -> bool,
}

impl PositionWalk<'_> {
    /// Same order as `book_render::flatten_category`: the section's own notes, then subsections.
    /// Recursion is bounded by category nesting depth, which is shallow (heading levels).
    fn visit_category(&mut self, node: &CategoryNode, chapter_path: &mut Vec<String>) {
        let shown = !(self.hides_category)(&node.category.name);
        if shown {
            chapter_path.push(node.category.heading_text().to_string());
        }
        self.visit_notes(&node.notes, chapter_path);
        for child in &node.children {
            self.visit_category(child, chapter_path);
        }
        if shown {
            chapter_path.pop();
        }
    }

    /// Depth-first preorder like `book_render::flatten_notes`, iterative because a chain can be
    /// thousands of notes long.
    fn visit_notes(&mut self, nodes: &[NoteNode], chapter_path: &[String]) {
        let mut pending: Vec<&NoteNode> = nodes.iter().rev().collect();
        while let Some(node) = pending.pop() {
            self.by_note_ulid.insert(
                node.note.id.ulid().to_string(),
                BookPosition {
                    chapter_path: chapter_path.to_vec(),
                    ordinal: self.next_ordinal,
                },
            );
            self.next_ordinal += 1;
            pending.extend(node.children.iter().rev());
        }
    }
}

#[cfg(test)]
#[path = "tests_position_index.rs"]
mod tests;
