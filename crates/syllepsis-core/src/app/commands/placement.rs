//! Placing a note in the sort tree relative to another note.

use chrono::Utc;
use std::collections::HashSet;

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::{Note, PriorEdge, PriorKind, PriorRef};
use crate::storage::{Book, NoteStore};

/// Put `note_id` directly after `after_id`, joined with `kind`, and move everything that
/// followed `after_id` to follow `note_id` instead (each keeps its own join kind). Without that
/// re-pointing the note and the old successors would be siblings ordered by ULID, so a newer note
/// lands after the whole existing chain instead of right after `after_id`. The moved note keeps
/// its own successors.
///
/// Refuses a placement that would make a cycle (`note_id` is `after_id` or one of its
/// predecessors). The moved note is saved first: if a later re-point fails, that successor still
/// follows `after_id`, so the order is off but nothing is detached.
///
/// Returns the ids of every note saved (the moved note, then the re-pointed successors) so the
/// shell can tell open editors their stored `prior` changed.
pub fn insert_note_after(
    book: &Book,
    note_id: &NoteId,
    after_id: &NoteId,
    kind: PriorKind,
) -> CoreResult<Vec<NoteId>> {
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

    let now = Utc::now();
    note.prior = Some(PriorEdge::follows(after.id.clone(), kind));
    note.metadata.dates.updated = now;
    book.save_note(&note)?;
    let mut saved_note_ids = vec![note.id.clone()];

    for mut successor in successors {
        if let Some(edge) = successor.prior.as_mut() {
            edge.target = PriorRef::Note(note.id.clone());
        }
        successor.metadata.dates.updated = now;
        book.save_note(&successor)?;
        saved_note_ids.push(successor.id);
    }
    Ok(saved_note_ids)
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
