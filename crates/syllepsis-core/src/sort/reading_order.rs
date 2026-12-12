//! The one walk over a [`SortTree`] in Book View reading order, shared by the renderer
//! (`book_render`), the position index and the placement previews so they can never disagree on
//! order: each category's heading, its own note chains depth-first, then its subcategories; loose
//! branches last, under no heading.

use crate::sort::tree::{CategoryNode, NoteNode, SortTree};

/// One step of the walk.
pub enum ReadingOrderStep<'a> {
    /// A category section starts. `heading_shown` is false for a category whose heading the
    /// caller hides; its notes still follow in place.
    Category {
        node: &'a CategoryNode,
        heading_shown: bool,
        /// Shown headings above this one (0 for a chapter, or under hidden ancestors only).
        shown_ancestor_headings: u16,
    },
    /// A note, in reading order.
    Note {
        node: &'a NoteNode,
        /// List nesting: 0 = not a list item, 1 = top-level list, up to the walk's cap.
        list_depth: u16,
        /// Shown headings from the chapter down to the note's section; empty for a loose note.
        chapter_path: &'a [String],
        /// The category whose section holds the note (shown or hidden); `None` when loose.
        section_category: Option<&'a str>,
    },
}

/// A walk in progress; call [`Self::category`] / [`Self::loose_notes`] (or [`Self::whole_tree`]).
pub struct ReadingOrderWalk<'h, Visit> {
    hides_category: &'h dyn Fn(&str) -> bool,
    max_list_depth: u16,
    chapter_path: Vec<String>,
    visit: Visit,
}

impl<'h, Visit: FnMut(ReadingOrderStep<'_>)> ReadingOrderWalk<'h, Visit> {
    /// `max_list_depth` caps list nesting (deeper items stay at the cap); at least 1 is assumed.
    pub fn new(
        hides_category: &'h dyn Fn(&str) -> bool,
        max_list_depth: u16,
        visit: Visit,
    ) -> Self {
        ReadingOrderWalk {
            hides_category,
            max_list_depth,
            chapter_path: Vec::new(),
            visit,
        }
    }

    /// Chapters in order, then the loose branches.
    pub fn whole_tree(&mut self, tree: &SortTree) {
        for root in &tree.roots {
            self.category(root);
        }
        self.loose_notes(&tree.branches);
    }

    /// One category section and its subsections. Recursion is bounded by category nesting
    /// depth, which is shallow (heading levels).
    pub fn category(&mut self, node: &CategoryNode) {
        let heading_shown = !(self.hides_category)(&node.category.name);
        (self.visit)(ReadingOrderStep::Category {
            node,
            heading_shown,
            shown_ancestor_headings: u16::try_from(self.chapter_path.len()).unwrap_or(u16::MAX),
        });
        if heading_shown {
            self.chapter_path
                .push(node.category.heading_text().to_string());
        }
        self.notes(&node.notes, Some(&node.category.name));
        for child in &node.children {
            self.category(child);
        }
        if heading_shown {
            self.chapter_path.pop();
        }
    }

    /// Branch notes, under no heading.
    pub fn loose_notes(&mut self, nodes: &[NoteNode]) {
        let saved_path = std::mem::take(&mut self.chapter_path);
        self.notes(nodes, None);
        self.chapter_path = saved_path;
    }

    /// Depth-first preorder over a note forest. A list item under a list item nests one deeper,
    /// up to the cap. Iterative with an explicit stack: a chain can be thousands of notes long,
    /// and callers run on small-stack threads (Tauri main thread, REST/MCP workers).
    fn notes(&mut self, nodes: &[NoteNode], section_category: Option<&str>) {
        // Pushed in reverse so the first sibling pops first, preserving document order.
        let mut pending: Vec<(&NoteNode, u16)> = nodes.iter().rev().map(|node| (node, 0)).collect();
        while let Some((node, parent_list_depth)) = pending.pop() {
            let is_list = node.join.is_list_item();
            let list_depth = if is_list {
                parent_list_depth.saturating_add(1).min(self.max_list_depth)
            } else {
                0
            };
            (self.visit)(ReadingOrderStep::Note {
                node,
                list_depth,
                chapter_path: &self.chapter_path,
                section_category,
            });
            // Children inherit this node's list depth only if this node is a list item.
            let child_parent_depth = if is_list { list_depth } else { 0 };
            pending.extend(
                node.children
                    .iter()
                    .rev()
                    .map(|child| (child, child_parent_depth)),
            );
        }
    }
}
