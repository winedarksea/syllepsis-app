//! The fact-check gate's check of a proposal: it must judge the proposed text, not the saved note,
//! since its verdict decides whether that text may replace the body. The prompt is built from a
//! transient note (the parent's id, title and summary, the proposal's body) that is never saved.
//! The verdict is bound to that text by `fact_checked_text_sha256` (see `commentary::apply`).

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::dialect::strip_comments;
use crate::model::{CommentaryKind, CommentaryStatus, CommentaryTargetField, Note};
use crate::pinlock::{unseal_commentary_note, BookKey};
use crate::storage::Book;

use super::read_note_for_llm;

/// The note to fact-check for `proposal_id`, an open body proposal of `target_note_id`. A
/// PIN-locked parent or sealed proposal is read only with `pin_key`, and refused without it.
pub fn fact_check_input_note_for_proposal(
    book: &Book,
    target_note_id: &NoteId,
    proposal_id: &NoteId,
    pin_key: Option<&BookKey>,
) -> CoreResult<Note> {
    let parent = read_note_for_llm(book, target_note_id, pin_key)?;
    let stored_proposal = book.read_commentary_note(proposal_id)?;
    let proposal = if stored_proposal.is_pin_locked() {
        let key = pin_key.ok_or_else(|| {
            CoreError::Locked(
                "this proposal is sealed with its PIN-locked note; unlock the note to check it"
                    .to_string(),
            )
        })?;
        unseal_commentary_note(&stored_proposal, key)?
    } else {
        stored_proposal
    };
    let metadata = proposal
        .commentary
        .as_ref()
        .ok_or_else(|| CoreError::InvalidBook("the proposal has no commentary metadata".into()))?;
    let is_open_body_proposal_of_target = metadata.kind == CommentaryKind::Proposal
        && matches!(
            metadata.status,
            CommentaryStatus::Open | CommentaryStatus::Locked
        )
        && metadata.target_field.unwrap_or(CommentaryTargetField::Body)
            == CommentaryTargetField::Body
        && metadata.parent_note_id.same_identity(target_note_id);
    if !is_open_body_proposal_of_target {
        return Err(CoreError::InvalidBook(
            "the fact-check gate can only check an open body proposal of this note".to_string(),
        ));
    }
    // A model judging nothing answers NO_CHECKABLE_CLAIMS, which passes: that must never approve
    // replacing the note with a blank body.
    if strip_comments(&proposal.body).trim().is_empty() {
        return Err(CoreError::Llm(
            "this proposal has no text to fact-check, so it cannot pass the fact-check gate"
                .to_string(),
        ));
    }
    let mut input = parent;
    input.body = proposal.body;
    Ok(input)
}

#[cfg(test)]
#[path = "tests_proposal_fact_check.rs"]
mod tests;
