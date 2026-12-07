//! Build the sort tree from prior relationships (core-concepts.md "Sorting Model").
//!
//! Every sorted note points at the note *or category* it follows. Categories point at their
//! parent category, forming nested chapters. This module turns a flat set of notes +
//! categories into a forest:
//!
//! - **roots** — top-level categories (chapters), each with its section notes and subsections.
//! - **branches** — sorted clusters not yet attached to the main narrative (e.g. five items
//!   grouped together but not placed under a chapter).
//! - **unsorted** — notes with no prior; they live in the unsorted queue, not the book.
//!
//! **Sibling order is deterministic without an explicit order field:** sibling categories sort
//! by `(heading_level, name)` (heading weight is the documented tiebreaker); sibling notes
//! sort by **ulid**, which is time-ordered, so children fall in creation order.

use std::collections::{HashMap, HashSet};

use crate::id::NoteId;
use crate::model::{Category, Note, PriorKind, PriorRef};

/// A note plus how it joins its prior, with its successor notes as children.
#[derive(Debug)]
pub struct NoteNode {
    pub note: Note,
    /// How this note joins its prior (paragraph/list/etc.).
    pub join: PriorKind,
    /// Notes whose prior is this note (≥2 means a branch; list items render as one list).
    pub children: Vec<NoteNode>,
}

/// The derived drop would recurse once per chain link and overflow on a long chain; unlink the
/// descendants onto a heap stack instead.
impl Drop for NoteNode {
    fn drop(&mut self) {
        let mut descendants = std::mem::take(&mut self.children);
        while let Some(mut descendant) = descendants.pop() {
            descendants.append(&mut descendant.children);
        }
    }
}

/// A category (chapter/section) with its opening notes and child categories.
#[derive(Debug)]
pub struct CategoryNode {
    pub category: Category,
    /// Notes whose prior is this category — the section's opening chains.
    pub notes: Vec<NoteNode>,
    pub children: Vec<CategoryNode>,
}

/// The full sorted structure of a book.
#[derive(Debug, Default)]
pub struct SortTree {
    pub roots: Vec<CategoryNode>,
    pub branches: Vec<NoteNode>,
    pub unsorted: Vec<Note>,
}

/// Context shared across the builders (read-only relationship maps + mutable note
/// pool and visited set so each note is placed exactly once).
struct Builder {
    notes: HashMap<String, Note>,
    children_of_note: HashMap<String, Vec<String>>,
    openers_of_category: HashMap<String, Vec<String>>,
    categories: HashMap<String, Category>,
    children_of_category: HashMap<Option<String>, Vec<String>>,
    visited: HashSet<String>,
}

/// Build the sort tree, consuming the notes and categories.
pub fn build(notes: Vec<Note>, categories: Vec<Category>) -> SortTree {
    let mut builder = Builder::new(notes, categories);

    // 1. Category forest, each placing its opener-note chains.
    let root_names = builder
        .children_of_category
        .get(&None)
        .cloned()
        .unwrap_or_default();
    let roots = root_names
        .into_iter()
        .map(|name| builder.build_category(&name))
        .collect();

    // 2. Branches: remaining sorted notes whose prior points outside the remaining set.
    let branches = builder.build_branches();

    // 3. Whatever is left with no prior is unsorted.
    let unsorted = builder
        .notes
        .into_values()
        .filter(|n| n.prior.is_none())
        .collect();

    SortTree {
        roots,
        branches,
        unsorted,
    }
}

/// Close the gaps left by notes removed from a rendering (hidden, archived, trashed, or withheld
/// from a publish): every kept note whose prior is a removed note is re-pointed, **in memory
/// only**, at that removed note's nearest kept predecessor (a kept note, a category, or a note
/// absent from both lists), keeping its own join kind. Without this the successors would point
/// at a missing parent and render as a branch at the end of the book.
///
/// If the removed chain ends with no prior at all (an unsorted removed note) or loops, the
/// successor is left unchanged, so it still renders as a branch rather than being guessed into
/// some other position.
pub fn bridge_priors_over_removed_notes(kept_notes: &mut [Note], removed_notes: &[Note]) {
    let removed_by_ulid: HashMap<&str, &Note> =
        removed_notes.iter().map(|n| (n.id.ulid(), n)).collect();
    for note in kept_notes.iter_mut() {
        let Some(edge) = note.prior.as_mut() else {
            continue;
        };
        let PriorRef::Note(parent) = &edge.target else {
            continue;
        };
        if !removed_by_ulid.contains_key(parent.ulid()) {
            continue;
        }
        if let Some(bridged_target) = bridged_prior_for_removed(parent, &removed_by_ulid) {
            edge.target = bridged_target;
        }
    }
}

/// Follow prior edges from a removed note until the first target that is not itself removed: the
/// prior a kept successor of `removed_parent` takes so it keeps its place. `None` when the removed
/// chain ends unsorted or loops. Shared by the in-memory render bridging above and the persisted
/// re-pointing done by merge and trash purge, so all three agree on where a successor lands.
pub fn bridged_prior_for_removed(
    removed_parent: &NoteId,
    removed_by_ulid: &HashMap<&str, &Note>,
) -> Option<PriorRef> {
    let mut visited: HashSet<&str> = HashSet::new();
    let mut current = removed_parent.ulid();
    loop {
        let removed = removed_by_ulid.get(current)?;
        if !visited.insert(current) {
            return None; // cycle among removed notes
        }
        match &removed.prior.as_ref()?.target {
            PriorRef::Note(next) if removed_by_ulid.contains_key(next.ulid()) => {
                current = next.ulid();
            }
            other => return Some(other.clone()),
        }
    }
}

impl Builder {
    fn new(notes: Vec<Note>, categories: Vec<Category>) -> Builder {
        let notes: HashMap<String, Note> = notes
            .into_iter()
            .map(|n| (n.id.ulid().to_string(), n))
            .collect();

        let mut children_of_note: HashMap<String, Vec<String>> = HashMap::new();
        let mut openers_of_category: HashMap<String, Vec<String>> = HashMap::new();
        for (ulid, note) in &notes {
            if let Some(edge) = &note.prior {
                match &edge.target {
                    PriorRef::Note(parent) => children_of_note
                        .entry(parent.ulid().to_string())
                        .or_default()
                        .push(ulid.clone()),
                    PriorRef::Category(name) => openers_of_category
                        .entry(name.clone())
                        .or_default()
                        .push(ulid.clone()),
                }
            }
        }
        // ulid sort == chronological order for sibling notes.
        for list in children_of_note.values_mut() {
            list.sort();
        }
        for list in openers_of_category.values_mut() {
            list.sort();
        }

        let mut categories_map = HashMap::new();
        let mut children_of_category: HashMap<Option<String>, Vec<String>> = HashMap::new();
        for category in categories {
            children_of_category
                .entry(category.parent.clone())
                .or_default()
                .push(category.name.clone());
            categories_map.insert(category.name.clone(), category);
        }
        // Sibling categories: heading weight is the tiebreaker, then name for determinism.
        for list in children_of_category.values_mut() {
            list.sort_by(|a, b| {
                let ca = &categories_map[a];
                let cb = &categories_map[b];
                ca.heading_level
                    .cmp(&cb.heading_level)
                    .then_with(|| a.cmp(b))
            });
        }

        Builder {
            notes,
            children_of_note,
            openers_of_category,
            categories: categories_map,
            children_of_category,
            visited: HashSet::new(),
        }
    }

    fn build_category(&mut self, name: &str) -> CategoryNode {
        let category = self
            .categories
            .get(name)
            .cloned()
            .unwrap_or_else(|| Category::new(name));
        let opener_ids = self
            .openers_of_category
            .get(name)
            .cloned()
            .unwrap_or_default();
        let notes = self.build_note_forest(opener_ids);
        let child_names = self
            .children_of_category
            .get(&Some(name.to_string()))
            .cloned()
            .unwrap_or_default();
        let children = child_names
            .into_iter()
            .map(|n| self.build_category(&n))
            .collect();
        CategoryNode {
            category,
            notes,
            children,
        }
    }

    /// Build note nodes for a list of ulids (already sorted), skipping any already placed.
    fn build_note_forest(&mut self, ulids: Vec<String>) -> Vec<NoteNode> {
        ulids
            .into_iter()
            .filter_map(|ulid| self.build_note(&ulid))
            .collect()
    }

    /// Build the subtree rooted at `ulid` depth-first, in the same preorder (and so with the same
    /// visited-set outcome on cycles) as a recursive walk, but with an explicit stack: chain depth
    /// is unbounded and callers run on small-stack threads.
    fn build_note(&mut self, ulid: &str) -> Option<NoteNode> {
        let mut stack: Vec<(NoteNode, std::vec::IntoIter<String>)> = vec![self.start_note(ulid)?];
        loop {
            let next_child_ulid = stack.last_mut().and_then(|(_, pending)| pending.next());
            match next_child_ulid {
                Some(child_ulid) => {
                    if let Some(child_frame) = self.start_note(&child_ulid) {
                        stack.push(child_frame);
                    }
                }
                None => {
                    let (finished, _) = stack.pop()?;
                    match stack.last_mut() {
                        Some((parent, _)) => parent.children.push(finished),
                        None => return Some(finished),
                    }
                }
            }
        }
    }

    /// Claim one note for placement: `None` if it was already placed (or is on a cycle) or is
    /// absent. Returns the childless node plus the ulids of its successors, still to be built.
    fn start_note(&mut self, ulid: &str) -> Option<(NoteNode, std::vec::IntoIter<String>)> {
        if !self.visited.insert(ulid.to_string()) {
            return None; // already placed, or a cycle — never render twice.
        }
        let note = self.notes.remove(ulid)?;
        let join = note.prior.as_ref().map(|e| e.kind).unwrap_or_default();
        let child_ids = self.children_of_note.get(ulid).cloned().unwrap_or_default();
        Some((
            NoteNode {
                note,
                join,
                children: Vec::new(),
            },
            child_ids.into_iter(),
        ))
    }

    /// After categories are placed, collect remaining sorted notes into branches. A branch
    /// root is a remaining note whose prior points outside the remaining set (a missing
    /// category, or a parent that was already placed/unsorted/missing).
    fn build_branches(&mut self) -> Vec<NoteNode> {
        let remaining: HashSet<String> = self
            .notes
            .iter()
            .filter(|(_, n)| n.prior.is_some())
            .map(|(ulid, _)| ulid.clone())
            .collect();

        let mut roots: Vec<String> = remaining
            .iter()
            .filter(|ulid| {
                let note = &self.notes[*ulid];
                match &note.prior.as_ref().unwrap().target {
                    PriorRef::Note(parent) => !remaining.contains(parent.ulid()),
                    PriorRef::Category(_) => true, // category missing (else it'd be placed)
                }
            })
            .cloned()
            .collect();
        roots.sort();
        let mut branches = self.build_note_forest(roots);

        // Pure cycles (no external root) — attach by ulid order so nothing is lost.
        let mut leftover: Vec<String> = self
            .notes
            .iter()
            .filter(|(ulid, n)| n.prior.is_some() && !self.visited.contains(*ulid))
            .map(|(ulid, _)| ulid.clone())
            .collect();
        leftover.sort();
        branches.extend(self.build_note_forest(leftover));
        branches
    }
}

#[cfg(test)]
#[path = "tests_bridge.rs"]
mod tests_bridge;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ObjectType, PriorEdge};

    fn note(title: &str) -> Note {
        Note::new(ObjectType::Note, title, "syllepsis_001")
    }

    #[test]
    fn places_section_chain_under_category() {
        let cat = Category::new("intro");
        let mut a = note("a");
        a.prior = Some(PriorEdge::starts_category("intro"));
        let mut b = note("b");
        b.prior = Some(PriorEdge::follows(a.id.clone(), PriorKind::NewParagraph));

        let tree = build(vec![b.clone(), a.clone()], vec![cat]);
        assert_eq!(tree.roots.len(), 1);
        let section = &tree.roots[0];
        assert_eq!(section.notes.len(), 1); // single opener: a
        assert_eq!(section.notes[0].note.id, a.id);
        assert_eq!(section.notes[0].children.len(), 1); // b follows a
        assert_eq!(section.notes[0].children[0].note.id, b.id);
        assert!(tree.unsorted.is_empty());
        assert!(tree.branches.is_empty());
    }

    #[test]
    fn unsorted_notes_stay_out_of_the_tree() {
        let lonely = note("quick capture");
        let tree = build(vec![lonely.clone()], vec![]);
        assert_eq!(tree.unsorted.len(), 1);
        assert!(tree.roots.is_empty());
    }

    #[test]
    fn detached_chain_becomes_a_branch() {
        // a → b, but a's prior points at a non-existent note → not under any category.
        let mut a = note("a");
        let ghost = note("ghost");
        a.prior = Some(PriorEdge::follows(
            ghost.id.clone(),
            PriorKind::NewParagraph,
        ));
        let mut b = note("b");
        b.prior = Some(PriorEdge::follows(a.id.clone(), PriorKind::NewParagraph));

        let tree = build(vec![a.clone(), b.clone()], vec![]);
        assert_eq!(tree.branches.len(), 1);
        assert_eq!(tree.branches[0].note.id, a.id);
        assert_eq!(tree.branches[0].children[0].note.id, b.id);
    }

    #[test]
    fn sibling_notes_order_by_creation() {
        // Two notes share the same category opener slot → branch; order is by ulid (time).
        let cat = Category::new("c");
        let mut first = note("first");
        first.prior = Some(PriorEdge::starts_category("c"));
        let mut second = note("second");
        second.prior = Some(PriorEdge::starts_category("c"));
        // `first` was constructed first, so its ulid sorts earlier.
        let tree = build(vec![second.clone(), first.clone()], vec![cat]);
        let openers = &tree.roots[0].notes;
        assert_eq!(openers.len(), 2);
        assert_eq!(openers[0].note.id, first.id);
        assert_eq!(openers[1].note.id, second.id);
    }

    #[test]
    fn pure_cycle_places_each_note_once() {
        let mut a = note("a");
        let mut b = note("b");
        a.prior = Some(PriorEdge::follows(b.id.clone(), PriorKind::NewParagraph));
        b.prior = Some(PriorEdge::follows(a.id.clone(), PriorKind::NewParagraph));
        let tree = build(vec![a.clone(), b.clone()], vec![]);
        // `a` sorts first by ulid, so it becomes the branch root and `b` its only child.
        assert_eq!(tree.branches.len(), 1);
        assert_eq!(tree.branches[0].note.id, a.id);
        assert_eq!(tree.branches[0].children.len(), 1);
        assert_eq!(tree.branches[0].children[0].note.id, b.id);
        assert!(tree.branches[0].children[0].children.is_empty());
    }
}
