//! Read-only views for the "Place in book" dialog: what a placement would do, and which notes a
//! note can be placed after. Nothing here writes.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::note_listings::NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS;
use super::placement::refuse_unaddable_category;
use super::placement_book_order::{book_reading_order, PlacementNoteRef, PlacementSnapshot};
use super::placement_plan::prior_note_target;
use super::placement_plan::{
    plan_note_placement, refuse_unsuitable_placement_target, PlacementPlan, PlacementTarget,
};
use super::placement_suggestions::note_and_descendant_ulids;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::Note;
use crate::storage::Book;

/// What placing a note would do, computed by applying the same plan the commit writes to an
/// in-memory copy of the book and reading the Book View order back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlacementPreview {
    /// The note just before the placed note in the Book View; `None` at the very start.
    pub previous: Option<PlacementNoteRef>,
    /// The note just after it; `None` at the very end.
    pub next: Option<PlacementNoteRef>,
    /// Shown chapter headings down to the note's new section; empty for a loose note.
    pub chapter_path: Vec<String>,
    /// Notes that followed the anchor and will follow the placed note instead (only those the
    /// Book View shows; hidden ones are moved too but not named).
    pub newly_following: Vec<PlacementNoteRef>,
    /// False when the Book View will not show the note even once placed (hidden by itself or a
    /// category, archived, trashed): the neighbours then say where it would sit.
    pub shown_in_book_view: bool,
    /// Why `place_note` would refuse this placement; the other fields are empty when set.
    pub refusal_reason: Option<String>,
}

impl PlacementPreview {
    fn refused(reason: String) -> Self {
        PlacementPreview {
            previous: None,
            next: None,
            chapter_path: Vec::new(),
            newly_following: Vec::new(),
            shown_in_book_view: false,
            refusal_reason: Some(reason),
        }
    }
}

/// Preview `place_note(note_id, target, add_category)`. A refused placement is an `Ok` preview
/// with `refusal_reason` set; only failing to read the book is an error.
pub fn preview_note_placement(
    book: &Book,
    note_id: &NoteId,
    target: &PlacementTarget,
    add_category: Option<&str>,
) -> CoreResult<PlacementPreview> {
    let snapshot = PlacementSnapshot::read(book)?;
    let plan = match plan_checked_like_place_note(&snapshot, note_id, target, add_category) {
        Ok(plan) => plan,
        Err(refusal) => return Ok(PlacementPreview::refused(refusal_text(refusal))),
    };
    let mut simulated_notes = snapshot.notes.clone();
    plan.apply_to_notes(&mut simulated_notes);
    if let Some(category_name) = add_category {
        add_category_in_memory(&mut simulated_notes, note_id, category_name);
    }
    let order = book_reading_order(
        &simulated_notes,
        &snapshot.categories,
        &snapshot.category_privacy,
        Some(note_id),
    );
    let simulated_by_ulid: HashMap<&str, &Note> =
        simulated_notes.iter().map(|n| (n.id.ulid(), n)).collect();
    let label_at = |index: usize| {
        order
            .get(index)
            .and_then(|entry| simulated_by_ulid.get(entry.ulid.as_str()))
            .map(|note| PlacementNoteRef::of(note))
    };
    let Some(index) = order.iter().position(|entry| entry.ulid == note_id.ulid()) else {
        return Err(CoreError::InvalidBook(format!(
            "the placed note {note_id} is missing from the simulated book order"
        )));
    };
    let placed_note = simulated_by_ulid[note_id.ulid()];
    Ok(PlacementPreview {
        previous: index.checked_sub(1).and_then(label_at),
        next: label_at(index + 1),
        chapter_path: order[index].chapter_path.clone(),
        newly_following: plan
            .successor_ids_to_repoint
            .iter()
            .filter_map(|id| simulated_by_ulid.get(id.ulid()))
            .filter(|note| snapshot.shows_in_book_view(note))
            .map(|note| PlacementNoteRef::of(note))
            .collect(),
        shown_in_book_view: snapshot.shows_in_book_view(placed_note),
        refusal_reason: None,
    })
}

/// The same checks, in the same order, as `place_note` makes before it writes.
fn plan_checked_like_place_note(
    snapshot: &PlacementSnapshot,
    note_id: &NoteId,
    target: &PlacementTarget,
    add_category: Option<&str>,
) -> CoreResult<PlacementPlan> {
    refuse_unsuitable_placement_target(&snapshot.notes, &snapshot.category_privacy, target)?;
    let plan = plan_note_placement(&snapshot.notes, &snapshot.categories, note_id, target)?;
    if let Some(category_name) = add_category {
        refuse_unaddable_category(category_name, &snapshot.category_privacy)?;
    }
    Ok(plan)
}

fn add_category_in_memory(notes: &mut [Note], note_id: &NoteId, category_name: &str) {
    if let Some(note) = notes.iter_mut().find(|n| n.id.same_identity(note_id)) {
        if !note.categories.iter().any(|name| name == category_name) {
            note.categories.push(category_name.to_string());
        }
    }
}

/// The user-facing sentence of a refusal, without the error kind's prefix.
pub(super) fn refusal_text(error: CoreError) -> String {
    match error {
        CoreError::InvalidBook(message) => message,
        CoreError::NotFound(what) => format!("{what} was not found"),
        other => other.to_string(),
    }
}

/// A note the placed note can go after, in Book View order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlacementTargetNote {
    pub id: String,
    pub title: String,
    /// Shown chapter headings down to the note's section; empty for a loose note.
    pub chapter_path: Vec<String>,
    /// The body's first non-blank line, so an untitled note can be told apart.
    pub excerpt: String,
}

/// Every note `note_id` can be placed after, in Book View order: notes in the book and shown in
/// the Book View, minus the note's own chain (placing after one of its successors would loop) and
/// minus notes outside the default search corpus (PIN-locked or excluded from search), which
/// `place_note` refuses as anchors.
pub fn placement_targets(book: &Book, note_id: &NoteId) -> CoreResult<Vec<PlacementTargetNote>> {
    let snapshot = PlacementSnapshot::read(book)?;
    let note = snapshot
        .note(note_id)
        .ok_or_else(|| CoreError::NotFound(note_id.to_string()))?;
    let mut successor_ulids_by_prior_ulid: HashMap<String, Vec<String>> = HashMap::new();
    for candidate in &snapshot.notes {
        if let Some(prior_ulid) = prior_note_target(candidate).map(NoteId::ulid) {
            successor_ulids_by_prior_ulid
                .entry(prior_ulid.to_string())
                .or_default()
                .push(candidate.id.ulid().to_string());
        }
    }
    let own_chain_ulids = note_and_descendant_ulids(note, &successor_ulids_by_prior_ulid);
    let notes_by_ulid: HashMap<&str, &Note> =
        snapshot.notes.iter().map(|n| (n.id.ulid(), n)).collect();
    let order = book_reading_order(
        &snapshot.notes,
        &snapshot.categories,
        &snapshot.category_privacy,
        None,
    );
    Ok(order
        .into_iter()
        .filter(|entry| !own_chain_ulids.contains(&entry.ulid))
        .filter_map(|entry| {
            let candidate = *notes_by_ulid.get(entry.ulid.as_str())?;
            if !snapshot
                .category_privacy
                .note_is_searchable_by_default(candidate)
            {
                return None;
            }
            Some(PlacementTargetNote {
                id: candidate.id.to_string(),
                title: candidate.title.clone(),
                chapter_path: entry.chapter_path,
                excerpt: first_body_line(candidate),
            })
        })
        .collect())
}

fn first_body_line(note: &Note) -> String {
    note.body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(NOTE_TITLE_ENTRY_BODY_LINE_MAX_CHARS)
        .collect()
}
