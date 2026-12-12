//! Placing a note in the sort tree relative to another note.

use chrono::Utc;

use super::placement_book_order::PlacementSnapshot;
use super::placement_plan::{
    plan_note_placement, refuse_unsuitable_placement_target, PlacementPlan, PlacementTarget,
};
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, PriorKind, PriorRef};
use crate::search::CategoryPrivacyFlags;
use crate::storage::{Book, NoteStore};

/// What [`place_note`] / [`insert_note_after`] saved, and what it could not move.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotePlacement {
    /// Every note saved: the moved note, then each re-pointed successor. The shell tells open
    /// editors their stored `prior` changed.
    pub saved_note_ids: Vec<NoteId>,
    /// One message per successor whose save failed; it still follows `after_id`.
    pub unmoved_successor_errors: Vec<String>,
    /// Note files that could not be read while looking for successors. Any of them that
    /// followed `after_id` was not moved.
    pub unreadable_note_count: usize,
}

impl NotePlacement {
    /// User-facing warnings for everything that was not moved.
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings = self.unmoved_successor_errors.clone();
        if self.unreadable_note_count > 0 {
            warnings.push(format!(
                "{} note file(s) could not be read; any that followed the original were not moved",
                self.unreadable_note_count
            ));
        }
        warnings
    }
}

/// Put `note_id` directly after `after_id`, joined with `kind`, and move everything that
/// followed `after_id` to follow `note_id` instead (each keeps its own join kind). Without that
/// re-pointing the note and the old successors would be siblings ordered by ULID, so a newer note
/// lands after the whole existing chain instead of right after `after_id`. The moved note keeps
/// its own successors.
///
/// Refuses (with nothing saved) a placement that would make a cycle (`note_id` is `after_id` or
/// one of its predecessors), or when the moved note itself cannot be saved. After that, a
/// successor whose save fails is reported in [`NotePlacement`] and the rest are still moved: it
/// keeps following `after_id`, so the order is off but nothing is detached.
///
/// No privacy or in-book checks on `after_id` (split places after an original that may be
/// unsorted); user-chosen placements go through [`place_note`].
pub fn insert_note_after(
    book: &Book,
    note_id: &NoteId,
    after_id: &NoteId,
    kind: PriorKind,
) -> CoreResult<NotePlacement> {
    let notes = book.store.read_all_notes()?;
    // Read right after the scan above, which refreshed it.
    let unreadable_note_count = book.store.unreadable_note_file_count();
    let categories = book.store.categories()?;
    let target = PlacementTarget::AfterNote {
        after_id: after_id.clone(),
        join: kind,
    };
    let plan = plan_note_placement(&notes, &categories, note_id, &target)?;
    commit_placement_plan(book, &plan, &notes, unreadable_note_count)
}

/// Place `note_id` at `target`: the one write path behind the "Place in book" dialog. With
/// `add_category`, the note is first tagged with it ([`add_note_category`]'s checks and
/// protections apply); a refused category or an unsuitable target refuses the whole placement
/// with nothing written. Then the note is saved with its new `prior`, then the re-pointed
/// successors (failures listed in [`NotePlacement`], as [`insert_note_after`] does).
pub fn place_note(
    book: &Book,
    note_id: &NoteId,
    target: &PlacementTarget,
    add_category: Option<&str>,
) -> CoreResult<NotePlacement> {
    let snapshot = PlacementSnapshot::read(book)?;
    // Same checks, same order, as `preview_note_placement`.
    refuse_unsuitable_placement_target(&snapshot.notes, &snapshot.category_privacy, target)?;
    let plan = plan_note_placement(&snapshot.notes, &snapshot.categories, note_id, target)?;
    if let Some(category_name) = add_category {
        add_note_category(book, note_id, category_name)?;
    }
    commit_placement_plan(book, &plan, &snapshot.notes, snapshot.unreadable_note_count)
}

/// Write a plan: the placed note first (re-read, so a category just added is kept), then each
/// successor from `notes`, the snapshot the plan was made from.
fn commit_placement_plan(
    book: &Book,
    plan: &PlacementPlan,
    notes: &[Note],
    unreadable_note_count: usize,
) -> CoreResult<NotePlacement> {
    let now = Utc::now();
    let mut note = book.store.read_note(&plan.note_id)?;
    note.prior = Some(plan.new_prior.clone());
    note.metadata.dates.updated = now;
    book.save_note(&note)?;
    let mut placement = NotePlacement {
        saved_note_ids: vec![note.id.clone()],
        unmoved_successor_errors: Vec::new(),
        unreadable_note_count,
    };

    for successor_id in &plan.successor_ids_to_repoint {
        let Some(mut successor) = notes
            .iter()
            .find(|candidate| candidate.id.same_identity(successor_id))
            .cloned()
        else {
            continue;
        };
        if let Some(edge) = successor.prior.as_mut() {
            edge.target = PriorRef::Note(note.id.clone());
        }
        successor.metadata.dates.updated = now;
        match book.save_note(&successor) {
            Ok(()) => placement.saved_note_ids.push(successor.id),
            Err(save_error) => placement.unmoved_successor_errors.push(format!(
                "'{}' could not be moved after '{}': {save_error}",
                successor.title, note.title
            )),
        }
    }
    Ok(placement)
}

/// Tag a note with `category_name` (accepting a placement suggestion). Refuses a category the API
/// may not name (hidden, hiding its notes, or excluded from search): suggestions never offer one,
/// and tagging with it would hide or exclude the note as a side effect.
///
/// The edit goes through [`update_note`](super::update_note) built from the stored note with only
/// the category list changed, so it gets the same category declaration, artifact purge and
/// PIN-lock protections as an editor save, and a client's stale copy can't overwrite the text.
/// Already tagged: nothing is written.
pub fn add_note_category(
    book: &Book,
    note_id: &NoteId,
    category_name: &str,
) -> CoreResult<NoteDto> {
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    refuse_unaddable_category(category_name, &category_privacy)?;
    let stored = book.store.read_note(note_id)?;
    if stored.categories.iter().any(|name| name == category_name) {
        return Ok(NoteDto::with_hidden_by_categories(
            &stored,
            &category_privacy,
        ));
    }
    let mut edit = NoteDto::from_note(&stored);
    edit.categories.push(category_name.to_string());
    // The stored body is the baseline, so the CRDT reconcile sees no text change.
    edit.baseline_body = Some(stored.body.clone());
    super::update_note(book, edit)
}

/// The category checks of [`add_note_category`], shared with the placement preview so it can
/// refuse up front what the commit would refuse.
pub(super) fn refuse_unaddable_category(
    category_name: &str,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<()> {
    if category_name.is_empty() || category_name.chars().any(char::is_whitespace) {
        return Err(CoreError::InvalidBook(format!(
            "'{category_name}' is not a category name (names are non-empty, without spaces)"
        )));
    }
    if category_privacy.withholds_category_from_api(category_name) {
        return Err(CoreError::InvalidBook(format!(
            "#{category_name} is hidden or excluded from search; add it from the note's \
             categories if you mean to"
        )));
    }
    Ok(())
}
