//! Split one note in two: the tail becomes a new note placed right after the original.

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::body_rewrite_guards::{
    mark_pack_note_locally_modified_if_body_changed, refuse_body_rewrite_of_lifecycle_locked_note,
    refuse_pin_locked_body_rewrite,
};
use super::placement::insert_note_after;
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::PackMembership;
use crate::model::{Note, PriorEdge, PriorKind};
use crate::storage::{Book, NoteStore};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SplitNoteRequest {
    pub note_id: String,
    pub split_at: usize,
    pub second_title: Option<String>,
}

/// Both halves of a split, plus every note whose stored `prior` the tail's placement rewrote
/// (the tail itself and the original's former successors).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitNoteOutcome {
    pub first: NoteDto,
    pub second: NoteDto,
    pub repositioned_note_ids: Vec<String>,
    /// Ordering problems after both halves were saved (a successor not moved, unreadable notes).
    /// The split itself succeeded; the UI shows these and reloads.
    pub placement_warnings: Vec<String>,
}

/// Refuses PIN-locked notes: like a merge, the offset and body it operates on come from
/// `book.store.read_note`'s raw stored representation — base64 ciphertext for a locked note — so
/// splitting it would slice ciphertext at an arbitrary byte offset with no relation to the AEAD
/// tag or the encoded chunks, corrupting both halves.
///
/// `split_at` is a UTF-8 byte offset into the stored body (the frontend converts from its UTF-16
/// index), and must fall on a character boundary.
///
/// The second note (holding the tail) is fully written before the first note is truncated, so a
/// failed save can never lose the tail text. If truncating the first note then fails, the second
/// note is removed again so the original note stays the only copy of its text.
///
/// The tail is placed right after the original ([`insert_note_after`]): the original's former
/// successors move to follow the tail. It joins as a list item of the same kind when the
/// original is one, else as a new paragraph. It is not a member of the original's packs: no pack
/// shipped it.
pub fn split_note(book: &Book, request: SplitNoteRequest) -> CoreResult<SplitNoteOutcome> {
    split_note_saving_with(book, request, |book, note| book.save_note(note))
}

/// [`split_note`] with the two note saves routed through `save_note`, so tests can fail either
/// save and prove the rollback keeps the original text whole.
pub(super) fn split_note_saving_with(
    book: &Book,
    request: SplitNoteRequest,
    mut save_note: impl FnMut(&Book, &Note) -> CoreResult<()>,
) -> CoreResult<SplitNoteOutcome> {
    let note_id = NoteId::parse(&request.note_id)?;
    let mut first = book.store.read_note(&note_id)?;
    refuse_pin_locked_body_rewrite(&first, "cannot split a PIN-locked note; unlock it first")?;
    refuse_body_rewrite_of_lifecycle_locked_note(book, &first)?;
    let split_at = request.split_at.min(first.body.len());
    if !first.body.is_char_boundary(split_at) {
        return Err(CoreError::InvalidBook(
            "split offset must be a UTF-8 character boundary".to_string(),
        ));
    }
    let second_body = first.body[split_at..].trim_start().to_string();
    let first_body = first.body[..split_at].trim_end().to_string();

    // `new_note` already persists an empty note; the filled-in copy is saved right after.
    let mut second = book.new_note(
        first.object_type,
        request
            .second_title
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| format!("{} (split)", first.title)),
    )?;
    second.summary = first.summary.clone();
    second.body = second_body;
    second.categories = first.categories.clone();
    second.location = first.location.clone();
    let tail_join_kind = first
        .prior
        .as_ref()
        .map(|edge| edge.kind)
        .filter(|kind| kind.is_list_item())
        .unwrap_or(PriorKind::NewParagraph);
    // Placed after the original already, so the tail is never unsorted even if the re-pointing
    // of the original's successors below fails.
    second.prior = Some(PriorEdge::follows(first.id.clone(), tail_join_kind));
    second.metadata.classification = first.metadata.classification.clone();
    second.metadata.lifecycle = first.metadata.lifecycle.clone();
    second.metadata.lifecycle.clear_trash_state_for_copy();
    second.metadata.packs = PackMembership::default();
    second.metadata.kanban = first.metadata.kanban.clone();
    // The tail is still text from the same import and source.
    second.metadata.origin = first.metadata.origin.clone();
    if let Err(save_error) = save_note(book, &second) {
        return Err(remove_partial_split_note(book, &second.id, save_error));
    }

    let original_body = std::mem::replace(&mut first.body, first_body);
    mark_pack_note_locally_modified_if_body_changed(&mut first, &original_body);
    first.metadata.dates.updated = Utc::now();
    if let Err(save_error) = save_note(book, &first) {
        // The first note is untouched on disk (atomic write), so it still holds the whole text.
        return Err(remove_partial_split_note(book, &second.id, save_error));
    }

    // Both halves are saved, so the split has happened: a placement problem from here on is
    // about order only, never text, and is reported as a warning. Returning an error instead
    // would invite a retry that splits the already-truncated original again.
    let (repositioned_note_ids, placement_warnings) =
        match insert_note_after(book, &second.id, &first.id, tail_join_kind) {
            Ok(placement) => (placement.saved_note_ids.clone(), placement.warnings()),
            Err(placement_error) => (
                Vec::new(),
                vec![format!(
                    "The note was split, but the notes that followed it could not be moved after \
                     the new note: {placement_error}"
                )],
            ),
        };
    // The in-memory tail matches what was saved apart from placement's `updated` stamp; a re-read
    // could fail and turn a completed split into an error.
    Ok(SplitNoteOutcome {
        first: NoteDto::from_note(&first),
        second: NoteDto::from_note(&second),
        repositioned_note_ids: repositioned_note_ids
            .iter()
            .map(|id| id.as_str().to_string())
            .collect(),
        placement_warnings,
    })
}

/// Roll back the second half of a failed split, returning the error that caused the rollback.
/// A failed rollback is reported alongside it: the leftover note duplicates text, it loses none.
fn remove_partial_split_note(book: &Book, second_id: &NoteId, cause: CoreError) -> CoreError {
    match book.delete_note(second_id) {
        Ok(()) => cause,
        Err(rollback_error) => CoreError::InvalidBook(format!(
            "split failed ({cause}); removing the partially created note {} also failed \
             ({rollback_error}), so it may duplicate part of the original note",
            second_id.as_str()
        )),
    }
}
