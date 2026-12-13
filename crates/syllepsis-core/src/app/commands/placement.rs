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

/// What [`place_note`] / [`insert_note_after`] saved, and what it could not do.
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
    /// Why `add_category` could not be added after the note was placed (the placement stands).
    pub category_not_added: Option<String>,
}

impl NotePlacement {
    /// User-facing warnings for everything that was not done.
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings = self.unmoved_successor_errors.clone();
        if self.unreadable_note_count > 0 {
            warnings.push(format!(
                "{} note file(s) could not be read; any that followed the original were not moved",
                self.unreadable_note_count
            ));
        }
        warnings.extend(self.category_not_added.iter().cloned());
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
    commit_placement_plan(&plan, &notes, |note| book.save_note(note)).map(|outcome| NotePlacement {
        unreadable_note_count,
        ..outcome
    })
}

/// Place `note_id` at `target`: the one write path behind the "Place in book" dialog.
///
/// Contract: an `Err` means nothing was written. Every check runs first (target, plan, and the
/// `add_category` name, same order as `preview_note_placement`); then the note is saved with its
/// new `prior`, then the re-pointed successors (failures listed, as [`insert_note_after`] does),
/// then `add_category` is added through [`add_note_category`] (its protections apply). A category
/// that cannot be added then is a warning: the placement stands.
pub fn place_note(
    book: &Book,
    note_id: &NoteId,
    target: &PlacementTarget,
    add_category: Option<&str>,
) -> CoreResult<NotePlacement> {
    place_note_saving_with(book, note_id, target, add_category, |note| {
        book.save_note(note)
    })
}

/// [`place_note`] with the `prior` saves routed through `save_note`, so tests can fail one.
pub(super) fn place_note_saving_with(
    book: &Book,
    note_id: &NoteId,
    target: &PlacementTarget,
    add_category: Option<&str>,
    save_note: impl FnMut(&Note) -> CoreResult<()>,
) -> CoreResult<NotePlacement> {
    let snapshot = PlacementSnapshot::read(book)?;
    refuse_unsuitable_placement_target(&snapshot.notes, &snapshot.category_privacy, target)?;
    let plan = plan_note_placement(&snapshot.notes, &snapshot.categories, note_id, target)?;
    if let Some(category_name) = add_category {
        refuse_unaddable_category(category_name, &snapshot.category_privacy)?;
    }
    let mut placement = commit_placement_plan(&plan, &snapshot.notes, save_note)?;
    placement.unreadable_note_count = snapshot.unreadable_note_count;
    if let Some(category_name) = add_category {
        // `update_note` keeps the stored `prior`, so tagging after the placement keeps it.
        if let Err(category_error) = add_note_category(book, note_id, category_name) {
            placement.category_not_added = Some(format!(
                "The note was placed, but #{category_name} could not be added: {category_error}"
            ));
        }
    }
    Ok(placement)
}

/// Write a plan from `notes`, the snapshot it was made from: the placed note first, then each
/// successor. Every note is resolved before the first write, so an `Err` means nothing was saved.
fn commit_placement_plan(
    plan: &PlacementPlan,
    notes: &[Note],
    mut save_note: impl FnMut(&Note) -> CoreResult<()>,
) -> CoreResult<NotePlacement> {
    let from_snapshot = |id: &NoteId| {
        notes
            .iter()
            .find(|candidate| candidate.id.same_identity(id))
            .cloned()
            .ok_or_else(|| {
                CoreError::InvalidBook(format!(
                    "note {id} is missing from the placement snapshot; nothing was moved"
                ))
            })
    };
    let mut note = from_snapshot(&plan.note_id)?;
    let successors = plan
        .successor_ids_to_repoint
        .iter()
        .map(from_snapshot)
        .collect::<CoreResult<Vec<Note>>>()?;
    let now = Utc::now();
    note.prior = Some(plan.new_prior.clone());
    // A placed note is no longer "kept as reference": if it is later removed from the book it
    // must wait in To place again rather than silently drop out of it.
    note.metadata.lifecycle.reference_only = false;
    note.metadata.dates.updated = now;
    save_note(&note)?;
    let mut placement = NotePlacement {
        saved_note_ids: vec![note.id.clone()],
        ..NotePlacement::default()
    };
    for mut successor in successors {
        if let Some(edge) = successor.prior.as_mut() {
            edge.target = PriorRef::Note(note.id.clone());
        }
        successor.metadata.dates.updated = now;
        match save_note(&successor) {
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
    let (tagged, _) =
        tag_note_with_checked_category(book, note_id, category_name, &category_privacy)?;
    Ok(tagged)
}

/// [`add_note_category`] after its category checks passed; also says whether anything was
/// written (false: the note already carried the category). Shared with the bulk command so it
/// checks the category once for many notes.
pub(super) fn tag_note_with_checked_category(
    book: &Book,
    note_id: &NoteId,
    category_name: &str,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<(NoteDto, bool)> {
    let stored = book.store.read_note(note_id)?;
    if stored.categories.iter().any(|name| name == category_name) {
        let unchanged = NoteDto::with_hidden_by_categories(&stored, category_privacy);
        return Ok((unchanged, false));
    }
    let mut edit = NoteDto::from_note(&stored);
    edit.categories.push(category_name.to_string());
    // The stored body is the baseline, so the CRDT reconcile sees no text change.
    edit.baseline_body = Some(stored.body.clone());
    Ok((super::update_note(book, edit)?, true))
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
