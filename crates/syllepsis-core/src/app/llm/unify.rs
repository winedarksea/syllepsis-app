//! AI unify (decision 3): the merge preview's "Draft with AI" drafts one body from the merge's
//! target and source notes. Like import chunks, the participants are folded into one transient
//! note that exists only to build the prompt; the reply goes back to the preview, never to
//! commentary (`store_llm_result_as_commentary` refuses [`LlmTask::Unify`]).
//!
//! Privacy: every participant is read through [`read_note_for_llm`], so a PIN-locked note is sent
//! only with the PIN session key the caller looked up at this read (WU9) and is refused without
//! it. Merge refuses PIN-locked participants today; this keeps unify correct if it ever allows
//! them. Hidden or search/publish-excluded notes get no extra gate, matching every other LLM tool:
//! the user picked them for this merge and runs the tool explicitly.

use crate::app::commands::{distinct_source_ids, MergeNotesRequest};
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::markdown::dialect::strip_comments;
use crate::model::{Note, ObjectType};
use crate::pinlock::BookKey;
use crate::storage::Book;

use super::read_note_for_llm;

/// Heads the target's section of the unify input.
const UNIFY_TARGET_LABEL: &str = "Target note (the merged note keeps this note's place and title):";
/// Heads each source's section, followed by "(i of n):".
const UNIFY_SOURCE_LABEL: &str = "Note to merge in";
const UNIFY_SECTION_SEPARATOR: &str = "\n\n---\n\n";
/// Opening fences a model may wrap the whole reply in, longest first so "```markdown" is not
/// read as "```" plus a stray word.
const WRAPPING_FENCE_OPENERS: [&str; 3] = ["```markdown", "```md", "```"];

/// The transient note carrying the unify input: the target's title, and a body holding the
/// labelled, comment-stripped text of the target and of each distinct source. It keeps the
/// target's id so the proposal names the note being merged into; it is never saved.
pub fn unify_input_note(
    book: &Book,
    request: &MergeNotesRequest,
    pin_key: Option<&BookKey>,
) -> CoreResult<Note> {
    let target_id = NoteId::parse(&request.target_note_id)?;
    let source_ids = distinct_source_ids(&target_id, &request.source_note_ids)?;
    if source_ids.is_empty() {
        return Err(CoreError::InvalidBook(
            "unify needs at least one note to merge into the target".to_string(),
        ));
    }
    let target = read_note_for_llm(book, &target_id, pin_key)?;
    let sources = source_ids
        .iter()
        .map(|source_id| read_note_for_llm(book, source_id, pin_key))
        .collect::<CoreResult<Vec<_>>>()?;

    let mut note = Note::new(
        ObjectType::Note,
        target.title.trim(),
        book.config.markdown.dialect_version.clone(),
    );
    note.id = target.id.clone();
    note.body = unify_input_body(&target, &sources);
    refuse_oversized_unify_input(&note.body, book.config.llm.unify_max_input_chars)?;
    Ok(note)
}

/// The labelled, comment-stripped text of the target and each source: the unify user turn. Pure
/// so the prompt eval tool can render it without a book.
pub fn unify_input_body(target: &Note, sources: &[Note]) -> String {
    let source_count = sources.len();
    let mut sections = vec![format!(
        "{UNIFY_TARGET_LABEL}\n{}",
        participant_text(target)
    )];
    for (index, source) in sources.iter().enumerate() {
        sections.push(format!(
            "{UNIFY_SOURCE_LABEL} ({} of {source_count}):\n{}",
            index + 1,
            participant_text(source)
        ));
    }
    sections.join(UNIFY_SECTION_SEPARATOR)
}

/// Refused, never truncated: a draft from part of the text would drop the rest from the merge,
/// whose commit trashes the sources. Checked before any prompt exists, so nothing is sent.
fn refuse_oversized_unify_input(input: &str, max_input_chars: usize) -> CoreResult<()> {
    let input_chars = input.chars().count();
    if input_chars > max_input_chars {
        return Err(CoreError::Llm(format!(
            "these notes are too long to draft with AI together ({input_chars} characters; the \
             limit is {max_input_chars}, set by llm.unify_max_input_chars). Edit the merged body \
             yourself, or merge fewer notes at a time."
        )));
    }
    Ok(())
}

/// Title, summary and comment-stripped body of one participant (comments are private asides).
fn participant_text(note: &Note) -> String {
    let mut parts = Vec::new();
    if !note.title.trim().is_empty() {
        parts.push(format!("Title: {}", note.title.trim()));
    }
    if !note.summary.trim().is_empty() {
        parts.push(format!("Summary: {}", note.summary.trim()));
    }
    parts.push(strip_comments(&note.body).trim().to_string());
    parts.join("\n")
}

/// The merged body from a unify reply: trimmed, with one fence wrapping the whole reply removed.
/// A reply holding any other fence is kept as is: "```a``` text ```b```" starts and ends with a
/// fence without being wrapped in one.
/// An empty reply is an error rather than a draft that would blank the preview's body.
pub fn unify_draft_body(reply: &str) -> CoreResult<String> {
    let trimmed = reply.trim();
    let unwrapped = WRAPPING_FENCE_OPENERS
        .iter()
        .find_map(|opener| {
            trimmed
                .strip_prefix(opener)
                .filter(|rest| rest.starts_with('\n'))
                .and_then(|rest| rest.trim_end().strip_suffix("```"))
                .filter(|inner| !inner.contains("```"))
        })
        .unwrap_or(trimmed)
        .trim();
    if unwrapped.is_empty() {
        return Err(CoreError::Llm(
            "the model returned an empty draft; the merged body was left unchanged".to_string(),
        ));
    }
    Ok(unwrapped.to_string())
}

#[cfg(test)]
#[path = "tests_unify.rs"]
mod tests;
