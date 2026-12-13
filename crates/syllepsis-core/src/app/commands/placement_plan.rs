//! The pure half of placing a note: from a snapshot of the book's notes, work out every `prior`
//! write a placement makes without doing any IO. Commit (`place_note`, `insert_note_after`, split)
//! and the preview both start from the same plan, so the preview shows what the commit writes.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Category, Note, PriorEdge, PriorKind, PriorRef};
use crate::search::CategoryPrivacyFlags;

/// Where a note goes in the book.
///
/// - `AfterNote`: directly after `after_id`, joined with `join`; whatever followed `after_id` now
///   follows the placed note (each keeps its own join kind).
/// - `UnderCategory`: the note opens `category`'s section (its `prior` becomes the category, so it
///   is in the book and a chapter opener). Several openers of one section are ordered by creation
///   (ulid), the sort tree's sibling rule, so the note's slot among them is fixed by its age.
///
/// Either way the placed note keeps its own successors: they move with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum PlacementTarget {
    AfterNote { after_id: NoteId, join: PriorKind },
    UnderCategory { category: String },
}

/// Every `prior` write one placement makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementPlan {
    pub note_id: NoteId,
    /// The placed note's new `prior`.
    pub new_prior: PriorEdge,
    /// Notes that followed the anchor and will follow the placed note instead, in snapshot order.
    pub successor_ids_to_repoint: Vec<NoteId>,
}

impl PlacementPlan {
    /// Apply the plan to an in-memory copy of the notes (the preview's simulation). Mirrors
    /// `commit_placement_plan` field for field.
    pub(crate) fn apply_to_notes(&self, notes: &mut [Note]) {
        let successor_ulids: HashSet<&str> = self
            .successor_ids_to_repoint
            .iter()
            .map(NoteId::ulid)
            .collect();
        for note in notes.iter_mut() {
            if note.id.same_identity(&self.note_id) {
                note.prior = Some(self.new_prior.clone());
                note.metadata.lifecycle.reference_only = false;
            } else if successor_ulids.contains(note.id.ulid()) {
                if let Some(edge) = note.prior.as_mut() {
                    edge.target = PriorRef::Note(self.note_id.clone());
                }
            }
        }
    }
}

/// Plan placing `note_id` at `target` over `notes` (every readable note of the book) and
/// `categories`. Refuses placing a note after itself, after one of its own successors (the order
/// would loop), after a note or under a category that does not exist.
///
/// No privacy or "is the anchor in the book" checks here: split places its tail after an
/// original that may be unsorted or hidden. User-facing placement adds those through
/// [`refuse_unsuitable_placement_target`].
pub fn plan_note_placement(
    notes: &[Note],
    categories: &[Category],
    note_id: &NoteId,
    target: &PlacementTarget,
) -> CoreResult<PlacementPlan> {
    let notes_by_ulid: HashMap<&str, &Note> = notes.iter().map(|n| (n.id.ulid(), n)).collect();
    let note = *notes_by_ulid
        .get(note_id.ulid())
        .ok_or_else(|| CoreError::NotFound(note_id.to_string()))?;
    match target {
        PlacementTarget::AfterNote { after_id, join } => {
            if note_id.same_identity(after_id) {
                return Err(CoreError::InvalidBook(
                    "a note cannot be placed after itself".to_string(),
                ));
            }
            let after = *notes_by_ulid
                .get(after_id.ulid())
                .ok_or_else(|| CoreError::NotFound(after_id.to_string()))?;
            refuse_placement_cycle(&notes_by_ulid, note, after)?;
            let successor_ids_to_repoint = notes
                .iter()
                .filter(|candidate| !candidate.id.same_identity(&note.id))
                .filter(|candidate| {
                    prior_note_target(candidate).is_some_and(|p| p.same_identity(&after.id))
                })
                .map(|candidate| candidate.id.clone())
                .collect();
            Ok(PlacementPlan {
                note_id: note.id.clone(),
                new_prior: PriorEdge::follows(after.id.clone(), *join),
                successor_ids_to_repoint,
            })
        }
        PlacementTarget::UnderCategory { category } => {
            // A prior naming an undeclared category renders as a loose branch at the end of the
            // book, not under a heading.
            if !categories.iter().any(|declared| &declared.name == category) {
                return Err(CoreError::NotFound(format!("category #{category}")));
            }
            Ok(PlacementPlan {
                note_id: note.id.clone(),
                new_prior: PriorEdge::starts_category(category.clone()),
                successor_ids_to_repoint: Vec::new(),
            })
        }
    }
}

/// The checks a user-chosen placement adds on top of [`plan_note_placement`]: an anchor must be
/// in the book (placing after a not-in-book note starts a loose branch) and in the default search
/// corpus (not hidden, archived, trashed, PIN-locked or excluded from search), the same gate
/// `placement_targets` and the suggestions apply, so a stale pick is never honoured.
pub fn refuse_unsuitable_placement_target(
    notes: &[Note],
    category_privacy: &CategoryPrivacyFlags,
    target: &PlacementTarget,
) -> CoreResult<()> {
    let PlacementTarget::AfterNote { after_id, .. } = target else {
        return Ok(());
    };
    let Some(anchor) = notes.iter().find(|n| n.id.same_identity(after_id)) else {
        return Err(CoreError::NotFound(after_id.to_string()));
    };
    if !anchor.is_sorted() {
        return Err(CoreError::InvalidBook(format!(
            "'{}' is not in the book yet, so nothing can be placed after it",
            anchor.title
        )));
    }
    if !category_privacy.note_is_searchable_by_default(anchor) {
        return Err(CoreError::InvalidBook(
            "that note is hidden, locked or excluded from search; choose another note to place \
             this one after"
                .to_string(),
        ));
    }
    Ok(())
}

/// The note id a stored `prior` follows, when it follows a note.
pub(crate) fn prior_note_target(note: &Note) -> Option<&NoteId> {
    match &note.prior.as_ref()?.target {
        PriorRef::Note(id) => Some(id),
        PriorRef::Category(_) => None,
    }
}

/// Walk `after`'s predecessors; meeting `note` there means `note → after → … → note`.
fn refuse_placement_cycle(
    notes_by_ulid: &HashMap<&str, &Note>,
    note: &Note,
    after: &Note,
) -> CoreResult<()> {
    let mut visited: HashSet<&str> = HashSet::from([after.id.ulid()]);
    let mut current_prior = prior_note_target(after);
    while let Some(predecessor_id) = current_prior {
        if predecessor_id.same_identity(&note.id) {
            return Err(CoreError::InvalidBook(format!(
                "cannot place '{}' after '{}': it comes before it, so the order would loop",
                note.title, after.title
            )));
        }
        if !visited.insert(predecessor_id.ulid()) {
            return Ok(()); // an existing loop not involving `note`
        }
        current_prior = notes_by_ulid
            .get(predecessor_id.ulid())
            .and_then(|predecessor| prior_note_target(predecessor));
    }
    Ok(())
}
