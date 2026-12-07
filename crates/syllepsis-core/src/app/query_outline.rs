//! The book outline for the localhost REST/MCP API: chapter headings and note titles in book
//! order, no note text.
//!
//! The order is the in-app book view's: the tree holds every note the book view shows, bridged
//! over removed (hidden, archived, trashed) notes as [`BookPositionIndex`] does, so a successor
//! keeps its chapter. Only then is the API gate applied: a note that is in the book view but not
//! served (search-excluded, PIN-locked, or withheld by a category) is skipped without moving its
//! successors, a withheld category's heading is left out (its served notes stay, under the
//! nearest shown heading), and a heading whose section ends up with no served note at all is
//! dropped, so an empty section cannot hint that private notes sit there.
//!
//! [`BookPositionIndex`]: crate::sort::BookPositionIndex

use serde::{Deserialize, Serialize};

use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::{Note, NoteVisibility};
use crate::search::CategoryPrivacyFlags;
use crate::sort::tree::{bridge_priors_over_removed_notes, build, CategoryNode, NoteNode};
use crate::storage::{Book, NoteStore};

/// Deeper categories clamp to this heading level, as in the book render.
const MAX_OUTLINE_HEADING_LEVEL: u8 = 6;

/// One line of the outline, in reading order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutlineEntry {
    Heading { level: u8, text: String },
    Note { id: String, title: String },
}

/// The served outline: chapters first, then sorted notes not yet placed under a chapter
/// (as the book view renders them). Unsorted notes are not part of the book and are left out.
pub fn served_book_outline(book: &Book) -> CoreResult<Vec<OutlineEntry>> {
    let category_privacy = category_privacy_flags(book)?;
    let (mut book_view_notes, removed_notes): (Vec<Note>, Vec<Note>) =
        book.store.read_all_notes()?.into_iter().partition(|note| {
            category_privacy.note_matches_visibility(note, NoteVisibility::Active)
        });
    bridge_priors_over_removed_notes(&mut book_view_notes, &removed_notes);
    let tree = build(book_view_notes, book.store.categories()?);
    let walk = OutlineWalk {
        category_privacy: &category_privacy,
    };
    let mut entries = Vec::new();
    for root in &tree.roots {
        walk.push_category(root, &mut entries);
    }
    walk.push_served_notes(&tree.branches, &mut entries);
    Ok(entries)
}

struct OutlineWalk<'a> {
    category_privacy: &'a CategoryPrivacyFlags,
}

impl OutlineWalk<'_> {
    /// The section's own notes, then its subsections (the book render's order). Recursion is
    /// bounded by category nesting, which is shallow; note chains are walked iteratively.
    fn push_category(&self, node: &CategoryNode, entries: &mut Vec<OutlineEntry>) {
        let mut section = Vec::new();
        self.push_served_notes(&node.notes, &mut section);
        for child in &node.children {
            self.push_category(child, &mut section);
        }
        let section_has_served_note = section
            .iter()
            .any(|entry| matches!(entry, OutlineEntry::Note { .. }));
        if !section_has_served_note {
            return;
        }
        if !self
            .category_privacy
            .withholds_category_from_api(&node.category.name)
        {
            entries.push(OutlineEntry::Heading {
                level: node
                    .category
                    .heading_level
                    .clamp(1, MAX_OUTLINE_HEADING_LEVEL),
                text: node.category.heading_text().to_string(),
            });
        }
        entries.append(&mut section);
    }

    /// Depth-first preorder over a note forest, emitting only served notes. Iterative: a chain
    /// can be thousands of notes long and the API runs on small-stack worker threads.
    fn push_served_notes(&self, nodes: &[NoteNode], entries: &mut Vec<OutlineEntry>) {
        let mut pending: Vec<&NoteNode> = nodes.iter().rev().collect();
        while let Some(node) = pending.pop() {
            if self
                .category_privacy
                .note_is_searchable_by_default(&node.note)
            {
                entries.push(OutlineEntry::Note {
                    id: node.note.id.to_string(),
                    title: node.note.title.clone(),
                });
            }
            pending.extend(node.children.iter().rev());
        }
    }
}

#[cfg(test)]
#[path = "query_outline_tests.rs"]
mod tests;
