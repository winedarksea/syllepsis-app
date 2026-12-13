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
    /// The text the user saw just before and just after the split point (a bounded stretch of
    /// each, chosen by the caller). The stored body must hold exactly this around `split_at`, so a
    /// body that changed after the split point was chosen is refused instead of cut in the wrong
    /// place.
    pub expected_text_before_split: String,
    pub expected_text_after_split: String,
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
/// index), and must fall on a character boundary with the request's expected text around it.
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
    let split_at = checked_split_offset(&first.body, &request)?;
    let second_body = first.body[split_at..].trim_start().to_string();
    let first_body = first.body[..split_at].trim_end().to_string();

    let tail_join_kind = derived_note_join_kind(&first);
    let mut second = new_note_derived_from(
        book,
        &first,
        request.second_title,
        &format!("{} (split)", first.title),
        tail_join_kind,
    )?;
    second.body = second_body;
    if let Err(save_error) = save_note(book, &second) {
        return Err(remove_partial_derived_note(
            book, &second.id, "split", save_error,
        ));
    }

    let original_body = std::mem::replace(&mut first.body, first_body);
    mark_pack_note_locally_modified_if_body_changed(&mut first, &original_body);
    first.metadata.dates.updated = Utc::now();
    if let Err(save_error) = save_note(book, &first) {
        // The first note is untouched on disk (atomic write), so it still holds the whole text.
        return Err(remove_partial_derived_note(
            book, &second.id, "split", save_error,
        ));
    }

    // Both halves are saved, so the split has happened: a placement problem from here on is
    // about order only, never text, and is reported as a warning. Returning an error instead
    // would invite a retry that splits the already-truncated original again.
    let (repositioned_note_ids, placement_warnings) =
        place_derived_note_after_original(book, &second.id, &first.id, tail_join_kind, "split");
    // The in-memory tail matches what was saved apart from placement's `updated` stamp; a re-read
    // could fail and turn a completed split into an error.
    Ok(SplitNoteOutcome {
        first: NoteDto::from_note(&first),
        second: NoteDto::from_note(&second),
        repositioned_note_ids,
        placement_warnings,
    })
}

/// `request.split_at`, checked to be a character boundary of `body` with the expected text on
/// either side of it. Nothing has been written when this refuses.
fn checked_split_offset(body: &str, request: &SplitNoteRequest) -> CoreResult<usize> {
    let split_at = request.split_at;
    if split_at > body.len() || !body.is_char_boundary(split_at) {
        return Err(CoreError::InvalidBook(
            "split offset must be a UTF-8 character boundary inside the note".to_string(),
        ));
    }
    let text_matches = body[..split_at].ends_with(&request.expected_text_before_split)
        && body[split_at..].starts_with(&request.expected_text_after_split);
    if !text_matches {
        return Err(CoreError::InvalidBook(
            "the note changed since the split point was chosen, so nothing was split; choose \
             where to split again"
                .to_string(),
        ));
    }
    Ok(split_at)
}

/// Move the original's former successors after the newly saved derived note. Both notes are saved
/// by now, so a problem here is about order only, never text, and comes back as a warning:
/// returning an error would invite a retry that cuts the already-shortened original again.
/// Returns the ids of every note whose stored `prior` changed, and the warnings.
pub(super) fn place_derived_note_after_original(
    book: &Book,
    derived_id: &NoteId,
    original_id: &NoteId,
    join_kind: PriorKind,
    action: &str,
) -> (Vec<String>, Vec<String>) {
    match insert_note_after(book, derived_id, original_id, join_kind) {
        Ok(placement) => (
            placement
                .saved_note_ids
                .iter()
                .map(|id| id.as_str().to_string())
                .collect(),
            placement.warnings(),
        ),
        Err(placement_error) => (
            Vec::new(),
            vec![format!(
                "The {action} was saved, but the notes that followed the original could not be \
                 moved after the new note: {placement_error}"
            )],
        ),
    }
}

/// How a note made from part of `original` joins right after it: as a list item of the same kind
/// when the original is one, else as a new paragraph.
pub(super) fn derived_note_join_kind(original: &Note) -> PriorKind {
    original
        .prior
        .as_ref()
        .map(|edge| edge.kind)
        .filter(|kind| kind.is_list_item())
        .unwrap_or(PriorKind::NewParagraph)
}

/// A new, still-empty note that takes over part of `original`'s text (split tail, extracted
/// range): it keeps the original's summary, categories, location, classification, lifecycle (minus
/// any Trash mark), kanban and origin, and follows the original in the book. It is not a member of
/// the original's packs: no pack shipped it. `new_note` has persisted an empty copy; the caller
/// fills in the body and saves it, and must remove it again ([`remove_partial_derived_note`]) if
/// any later step fails.
pub(super) fn new_note_derived_from(
    book: &Book,
    original: &Note,
    requested_title: Option<String>,
    fallback_title: &str,
    join_kind: PriorKind,
) -> CoreResult<Note> {
    let title = requested_title
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| fallback_title.to_string());
    let mut derived = book.new_note(original.object_type, title)?;
    derived.summary = original.summary.clone();
    derived.categories = original.categories.clone();
    derived.location = original.location.clone();
    // Placed after the original already, so the new note is never unsorted even if the
    // re-pointing of the original's successors afterwards fails.
    derived.prior = Some(PriorEdge::follows(original.id.clone(), join_kind));
    derived.metadata.classification = original.metadata.classification.clone();
    derived.metadata.lifecycle = original.metadata.lifecycle.clone();
    derived.metadata.lifecycle.clear_trash_state_for_copy();
    derived.metadata.packs = PackMembership::default();
    derived.metadata.kanban = original.metadata.kanban.clone();
    // The moved text is still text from the same import and source.
    derived.metadata.origin = original.metadata.origin.clone();
    Ok(derived)
}

/// Roll back the new note of a failed split or extract, returning the error that caused the
/// rollback. A failed rollback is reported alongside it: the leftover note duplicates text, it
/// loses none.
pub(super) fn remove_partial_derived_note(
    book: &Book,
    derived_id: &NoteId,
    action: &str,
    cause: CoreError,
) -> CoreError {
    match book.delete_note(derived_id) {
        Ok(()) => cause,
        Err(rollback_error) => CoreError::InvalidBook(format!(
            "{action} failed ({cause}); removing the partially created note {} also failed \
             ({rollback_error}), so it may duplicate part of the original note",
            derived_id.as_str()
        )),
    }
}
