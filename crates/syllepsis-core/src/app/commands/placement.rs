//! Placing a note in the sort tree relative to another note.

use chrono::Utc;
use std::collections::HashSet;

use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, PriorEdge, PriorKind, PriorRef};
use crate::storage::{Book, NoteStore};

/// What [`insert_note_after`] saved, and what it could not move.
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
pub fn insert_note_after(
    book: &Book,
    note_id: &NoteId,
    after_id: &NoteId,
    kind: PriorKind,
) -> CoreResult<NotePlacement> {
    if note_id.same_identity(after_id) {
        return Err(CoreError::InvalidBook(
            "a note cannot be placed after itself".to_string(),
        ));
    }
    let mut note = book.store.read_note(note_id)?;
    let after = book.store.read_note(after_id)?;
    refuse_placement_cycle(book, &note, &after)?;

    let successors: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|candidate| !candidate.id.same_identity(&note.id))
        .filter(|candidate| {
            prior_note_target(candidate).is_some_and(|p| p.same_identity(&after.id))
        })
        .collect();
    // Read right after the scan above, which refreshed it.
    let unreadable_note_count = book.store.unreadable_note_file_count();

    let now = Utc::now();
    note.prior = Some(PriorEdge::follows(after.id.clone(), kind));
    note.metadata.dates.updated = now;
    book.save_note(&note)?;
    let mut placement = NotePlacement {
        saved_note_ids: vec![note.id.clone()],
        unmoved_successor_errors: Vec::new(),
        unreadable_note_count,
    };

    for mut successor in successors {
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
    if category_name.is_empty() || category_name.chars().any(char::is_whitespace) {
        return Err(CoreError::InvalidBook(format!(
            "'{category_name}' is not a category name (names are non-empty, without spaces)"
        )));
    }
    let category_privacy = crate::app::search::category_privacy_flags(book)?;
    if category_privacy.withholds_category_from_api(category_name) {
        return Err(CoreError::InvalidBook(format!(
            "#{category_name} is hidden or excluded from search; add it from the note's \
             categories if you mean to"
        )));
    }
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

fn prior_note_target(note: &Note) -> Option<&NoteId> {
    match &note.prior.as_ref()?.target {
        PriorRef::Note(id) => Some(id),
        PriorRef::Category(_) => None,
    }
}

/// Walk `after`'s predecessors; meeting `note` there means `note → after → … → note`.
fn refuse_placement_cycle(book: &Book, note: &Note, after: &Note) -> CoreResult<()> {
    let mut visited: HashSet<String> = HashSet::from([after.id.ulid().to_string()]);
    let mut current_prior = prior_note_target(after).cloned();
    while let Some(predecessor_id) = current_prior {
        if predecessor_id.same_identity(&note.id) {
            return Err(CoreError::InvalidBook(format!(
                "cannot place '{}' after '{}': it comes before it, so the order would loop",
                note.title, after.title
            )));
        }
        if !visited.insert(predecessor_id.ulid().to_string()) {
            return Ok(()); // an existing loop not involving `note`
        }
        current_prior = match book.store.read_note_if_exists(&predecessor_id)? {
            Some(predecessor) => prior_note_target(&predecessor).cloned(),
            None => None,
        };
    }
    Ok(())
}
