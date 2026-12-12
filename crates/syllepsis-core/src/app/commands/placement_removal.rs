//! Taking notes out of the book ("Remove from book…"). Nothing is deleted: a removed note keeps its
//! text and categories, loses its `prior`, and so is "not in book" and back in the Notebox.
//!
//! Categories (tags) never decide book membership, only `prior` does (`Note::is_sorted`), so a
//! chapter opener leaves the book by losing its `prior` too; no note's categories change.
//!
//! Every note outside the removed set that followed a removed note is re-pointed (keeping its own
//! join kind) at the removed chain's nearest kept predecessor, by the same rule the Book View uses
//! to bridge over hidden notes (`sort::bridged_prior_for_removed`). Without it the followers would
//! point at a not-in-book note and fall to the end of the book as a loose branch.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::placement_book_order::{book_reading_order, PlacementNoteRef, PlacementSnapshot};
use super::placement_plan::prior_note_target;
use super::placement_preview::refusal_text;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, PriorRef};
use crate::sort::bridged_prior_for_removed;
use crate::storage::{Book, NoteStore};

/// Which notes leave the book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum RemovalScope {
    /// Only this note; its followers re-attach to the note before it.
    OnlyThisNote,
    /// This note and every note after it in its section of the Book View (up to the next heading,
    /// subsections excluded; to the end of the book for a loose note).
    ThisNoteAndFollowingInChapter,
}

/// Every write one removal makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalPlan {
    /// Notes whose `prior` is cleared, in Book View reading order.
    pub leaving_note_ids: Vec<NoteId>,
    /// Notes that followed a leaving note, with the target they follow instead.
    pub reattachments: Vec<(NoteId, PriorRef)>,
}

impl RemovalPlan {
    fn apply_to_notes(&self, notes: &mut [Note]) {
        let leaving: HashSet<&str> = self.leaving_note_ids.iter().map(NoteId::ulid).collect();
        let new_targets: HashMap<&str, &PriorRef> = self
            .reattachments
            .iter()
            .map(|(id, target)| (id.ulid(), target))
            .collect();
        for note in notes.iter_mut() {
            if leaving.contains(note.id.ulid()) {
                note.prior = None;
            } else if let Some(target) = new_targets.get(note.id.ulid()) {
                if let Some(edge) = note.prior.as_mut() {
                    edge.target = (*target).clone();
                }
            }
        }
    }
}

/// Plan removing `note_id` (and, by `scope`, the rest of its section) from the book.
pub(crate) fn plan_note_removal(
    snapshot: &PlacementSnapshot,
    note_id: &NoteId,
    scope: RemovalScope,
) -> CoreResult<RemovalPlan> {
    let note = snapshot
        .note(note_id)
        .ok_or_else(|| CoreError::NotFound(note_id.to_string()))?;
    if !note.is_sorted() {
        return Err(CoreError::InvalidBook(format!(
            "'{}' is not in the book",
            note.title
        )));
    }
    let leaving_note_ids = match scope {
        RemovalScope::OnlyThisNote => vec![note.id.clone()],
        RemovalScope::ThisNoteAndFollowingInChapter => rest_of_section(snapshot, note)?,
    };
    let leaving_by_ulid: HashMap<&str, &Note> = leaving_note_ids
        .iter()
        .filter_map(|id| snapshot.note(id))
        .map(|leaving| (leaving.id.ulid(), leaving))
        .collect();
    let mut reattachments = Vec::new();
    for follower in &snapshot.notes {
        if leaving_by_ulid.contains_key(follower.id.ulid()) {
            continue;
        }
        let Some(leaving_prior) = prior_note_target(follower) else {
            continue;
        };
        if !leaving_by_ulid.contains_key(leaving_prior.ulid()) {
            continue;
        }
        let Some(new_target) = bridged_prior_for_removed(leaving_prior, &leaving_by_ulid) else {
            return Err(CoreError::InvalidBook(format!(
                "the notes before '{}' loop, so the notes after it have nowhere to re-attach",
                note.title
            )));
        };
        reattachments.push((follower.id.clone(), new_target));
    }
    Ok(RemovalPlan {
        leaving_note_ids,
        reattachments,
    })
}

/// The note and the notes after it in its Book View section, in reading order.
fn rest_of_section(snapshot: &PlacementSnapshot, note: &Note) -> CoreResult<Vec<NoteId>> {
    let order = book_reading_order(
        &snapshot.notes,
        &snapshot.categories,
        &snapshot.category_privacy,
        None,
    );
    let Some(start) = order.iter().position(|entry| entry.ulid == note.id.ulid()) else {
        return Err(CoreError::InvalidBook(format!(
            "'{}' is not shown in the Book View (hidden, archived or in the Trash), so it has no \
             notes after it there; remove only this note instead",
            note.title
        )));
    };
    let section = order[start].section_category.clone();
    let notes_by_ulid: HashMap<&str, &Note> =
        snapshot.notes.iter().map(|n| (n.id.ulid(), n)).collect();
    Ok(order[start..]
        .iter()
        .take_while(|entry| entry.section_category == section)
        .filter_map(|entry| notes_by_ulid.get(entry.ulid.as_str()))
        .map(|leaving| leaving.id.clone())
        .collect())
}

/// What [`remove_note_from_book`] saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteRemoval {
    /// Every note saved (re-attached followers, then removed notes); open editors reload these.
    pub saved_note_ids: Vec<String>,
    /// Notes now out of the book. Shorter than planned (possibly empty) when a save failed.
    pub removed_note_ids: Vec<String>,
    /// What could not be done, for the user.
    pub warnings: Vec<String>,
}

/// Remove `note_id` (and, by `scope`, the rest of its section) from the book.
///
/// Write order keeps every note attached whatever fails: followers are re-attached first, and if
/// any of them cannot be saved nothing is removed (a removed note would strand it). Removed notes
/// are then cleared last-to-first, stopping at the first failure, so each note still in the book
/// keeps an in-book predecessor.
pub fn remove_note_from_book(
    book: &Book,
    note_id: &NoteId,
    scope: RemovalScope,
) -> CoreResult<NoteRemoval> {
    let snapshot = PlacementSnapshot::read(book)?;
    let plan = plan_note_removal(&snapshot, note_id, scope)?;
    let now = Utc::now();
    let mut removal = NoteRemoval::default();
    for (follower_id, new_target) in &plan.reattachments {
        let Some(mut follower) = snapshot.note(follower_id).cloned() else {
            continue;
        };
        if let Some(edge) = follower.prior.as_mut() {
            edge.target = new_target.clone();
        }
        follower.metadata.dates.updated = now;
        match book.save_note(&follower) {
            Ok(()) => removal.saved_note_ids.push(follower.id.to_string()),
            Err(save_error) => removal.warnings.push(format!(
                "'{}' could not be re-attached ({save_error}), so nothing was removed from the book",
                follower.title
            )),
        }
    }
    if !removal.warnings.is_empty() {
        return Ok(removal);
    }
    for leaving_id in plan.leaving_note_ids.iter().rev() {
        let saved = book.store.read_note(leaving_id).and_then(|mut leaving| {
            leaving.prior = None;
            leaving.metadata.dates.updated = now;
            book.save_note(&leaving).map(|()| leaving)
        });
        let leaving = match saved {
            Ok(leaving) => leaving,
            Err(save_error) => {
                removal.warnings.push(format!(
                    "a note could not be removed from the book ({save_error}); it and the notes \
                     before it stay in the book"
                ));
                break;
            }
        };
        removal.saved_note_ids.push(leaving.id.to_string());
        removal.removed_note_ids.push(leaving.id.to_string());
    }
    removal.removed_note_ids.reverse();
    Ok(removal)
}

/// A note that stays in the book but re-attaches elsewhere, and where it ends up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct RemovalReattachment {
    pub note: PlacementNoteRef,
    /// The note it will come right after in the Book View; `None` at the very start.
    pub now_after: Option<PlacementNoteRef>,
    /// Shown chapter headings down to its section after the removal.
    pub chapter_path: Vec<String>,
}

/// What [`remove_note_from_book`] would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteRemovalPreview {
    /// Notes that leave the book and return to the Notebox, in reading order.
    pub leaving_book: Vec<PlacementNoteRef>,
    /// Book View notes that re-attach, in reading order after the removal.
    pub reattached: Vec<RemovalReattachment>,
    /// Followers the Book View does not show (hidden, archived, trashed) that are re-attached too.
    pub hidden_reattached_note_count: usize,
    /// Why the removal would be refused; the other fields are empty when set.
    pub refusal_reason: Option<String>,
}

/// Preview [`remove_note_from_book`] by applying its plan to an in-memory copy of the book.
pub fn preview_note_removal(
    book: &Book,
    note_id: &NoteId,
    scope: RemovalScope,
) -> CoreResult<NoteRemovalPreview> {
    let snapshot = PlacementSnapshot::read(book)?;
    let plan = match plan_note_removal(&snapshot, note_id, scope) {
        Ok(plan) => plan,
        Err(refusal) => {
            return Ok(NoteRemovalPreview {
                leaving_book: Vec::new(),
                reattached: Vec::new(),
                hidden_reattached_note_count: 0,
                refusal_reason: Some(refusal_text(refusal)),
            })
        }
    };
    let mut simulated_notes = snapshot.notes.clone();
    plan.apply_to_notes(&mut simulated_notes);
    let order = book_reading_order(
        &simulated_notes,
        &snapshot.categories,
        &snapshot.category_privacy,
        None,
    );
    let simulated_by_ulid: HashMap<&str, &Note> =
        simulated_notes.iter().map(|n| (n.id.ulid(), n)).collect();
    let reattached_ulids: HashSet<&str> =
        plan.reattachments.iter().map(|(id, _)| id.ulid()).collect();
    let reattached: Vec<RemovalReattachment> = order
        .iter()
        .enumerate()
        .filter(|(_, entry)| reattached_ulids.contains(entry.ulid.as_str()))
        .filter_map(|(index, entry)| {
            let note = simulated_by_ulid.get(entry.ulid.as_str())?;
            let now_after = index
                .checked_sub(1)
                .and_then(|previous| simulated_by_ulid.get(order[previous].ulid.as_str()))
                .map(|previous| PlacementNoteRef::of(previous));
            Some(RemovalReattachment {
                note: PlacementNoteRef::of(note),
                now_after,
                chapter_path: entry.chapter_path.clone(),
            })
        })
        .collect();
    Ok(NoteRemovalPreview {
        leaving_book: plan
            .leaving_note_ids
            .iter()
            .filter_map(|id| snapshot.note(id))
            .map(PlacementNoteRef::of)
            .collect(),
        hidden_reattached_note_count: plan.reattachments.len() - reattached.len(),
        reattached,
        refusal_reason: None,
    })
}
