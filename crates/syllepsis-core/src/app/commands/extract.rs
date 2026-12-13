//! Extract a range of one note's body into a new note, leaving a link to it where the text was.

use chrono::Utc;
use serde::{Deserialize, Serialize};

use super::body_rewrite_guards::{
    mark_pack_note_locally_modified_if_body_changed, refuse_body_rewrite_of_lifecycle_locked_note,
    refuse_pin_locked_body_rewrite,
};
use super::split::{
    derived_note_join_kind, new_note_derived_from, place_derived_note_after_original,
    remove_partial_derived_note,
};
use crate::app::dto::NoteDto;
use crate::app::note_link_targets::note_link_label;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::Note;
use crate::note_links::note_link_markdown;
use crate::storage::{Book, NoteStore};

const EXTRACT_ACTION_NAME: &str = "extract";
/// The new note's title when none was given and the source note is untitled too. The editor's
/// link preview shows the same label, so what the user previewed is what gets saved.
pub(super) const UNTITLED_SOURCE_EXTRACT_TITLE: &str = "Extract";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ExtractNoteRangeRequest {
    pub note_id: String,
    /// UTF-8 byte offsets into the stored body (the frontend converts from UTF-16 indices).
    pub range_start: usize,
    pub range_end: usize,
    /// The text the user saw selected. The stored body must hold exactly this at the range, so a
    /// body that changed after the selection was made is refused instead of cut in the wrong place.
    pub expected_text: String,
    pub new_title: Option<String>,
}

/// The shortened original (with its link), the new note, and every note whose stored `prior` the
/// new note's placement rewrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractNoteRangeOutcome {
    pub source: NoteDto,
    pub extracted: NoteDto,
    pub repositioned_note_ids: Vec<String>,
    /// Ordering problems after both notes were saved; the extract itself succeeded.
    pub placement_warnings: Vec<String>,
}

/// Moves `body[range_start..range_end]` (minus surrounding whitespace, which stays where it was)
/// into a new note and puts `[New title](syllepsis://note/<id>)` in its place, so the original
/// reads on and points to the moved text.
///
/// Same safety as [`super::split_note`]: PIN-locked and lifecycle-locked notes are refused; the new
/// note is fully written before the original is rewritten, and if rewriting the original fails the
/// new note is removed again, so the original stays the only copy of its text. The new note
/// follows the original in the book and inherits its metadata like a split tail.
pub fn extract_note_range(
    book: &Book,
    request: ExtractNoteRangeRequest,
) -> CoreResult<ExtractNoteRangeOutcome> {
    extract_note_range_saving_with(book, request, |book, note| book.save_note(note))
}

/// [`extract_note_range`] with both note saves routed through `save_note`, so tests can fail
/// either save and prove the rollback keeps the original text whole.
pub(super) fn extract_note_range_saving_with(
    book: &Book,
    request: ExtractNoteRangeRequest,
    mut save_note: impl FnMut(&Book, &Note) -> CoreResult<()>,
) -> CoreResult<ExtractNoteRangeOutcome> {
    let note_id = NoteId::parse(&request.note_id)?;
    let mut source = book.store.read_note(&note_id)?;
    refuse_pin_locked_body_rewrite(
        &source,
        "cannot extract from a PIN-locked note; unlock it first",
    )?;
    refuse_body_rewrite_of_lifecycle_locked_note(book, &source)?;
    let moved_range = trimmed_extract_range(&source.body, &request)?;
    let moved_text = source.body[moved_range.clone()].to_string();

    let join_kind = derived_note_join_kind(&source);
    let mut extracted = new_note_derived_from(
        book,
        &source,
        request.new_title,
        &extract_fallback_title(&source.title),
        join_kind,
    )?;
    extracted.body = moved_text;
    if let Err(save_error) = save_note(book, &extracted) {
        return Err(remove_partial_derived_note(
            book,
            &extracted.id,
            EXTRACT_ACTION_NAME,
            save_error,
        ));
    }

    let link = note_link_markdown(&note_link_label(&extracted), extracted.id.as_str(), None);
    let source_body_with_link = format!(
        "{}{}{}",
        &source.body[..moved_range.start],
        link,
        &source.body[moved_range.end..]
    );
    let original_body = std::mem::replace(&mut source.body, source_body_with_link);
    mark_pack_note_locally_modified_if_body_changed(&mut source, &original_body);
    source.metadata.dates.updated = Utc::now();
    if let Err(save_error) = save_note(book, &source) {
        // The original is untouched on disk (atomic write), so it still holds the moved text.
        return Err(remove_partial_derived_note(
            book,
            &extracted.id,
            EXTRACT_ACTION_NAME,
            save_error,
        ));
    }

    let (repositioned_note_ids, placement_warnings) = place_derived_note_after_original(
        book,
        &extracted.id,
        &source.id,
        join_kind,
        EXTRACT_ACTION_NAME,
    );
    Ok(ExtractNoteRangeOutcome {
        source: NoteDto::from_note(&source),
        extracted: NoteDto::from_note(&extracted),
        repositioned_note_ids,
        placement_warnings,
    })
}

/// The new note's title when the request names none: "<source title> (extract)", or a fixed label
/// for an untitled source (never " (extract)" with a dangling space).
fn extract_fallback_title(source_title: &str) -> String {
    let source_title = source_title.trim();
    if source_title.is_empty() {
        UNTITLED_SOURCE_EXTRACT_TITLE.to_string()
    } else {
        format!("{source_title} (extract)")
    }
}

/// The requested range, checked against the stored body and narrowed past leading and trailing
/// whitespace: the paragraph breaks around a selected block stay in the original, around the link.
fn trimmed_extract_range(
    body: &str,
    request: &ExtractNoteRangeRequest,
) -> CoreResult<std::ops::Range<usize>> {
    let (start, end) = (request.range_start, request.range_end);
    if start > end
        || end > body.len()
        || !body.is_char_boundary(start)
        || !body.is_char_boundary(end)
    {
        return Err(CoreError::InvalidBook(
            "the text to extract is not a valid range of this note".to_string(),
        ));
    }
    let selected = &body[start..end];
    if selected != request.expected_text {
        return Err(CoreError::InvalidBook(
            "the note changed since the text was selected, so nothing was extracted; select it \
             again"
                .to_string(),
        ));
    }
    let leading_whitespace = selected.len() - selected.trim_start().len();
    let trailing_whitespace = selected.len() - selected.trim_end().len();
    if selected.trim().is_empty() {
        return Err(CoreError::InvalidBook(
            "select some text to extract".to_string(),
        ));
    }
    Ok(start + leading_whitespace..end - trailing_whitespace)
}
