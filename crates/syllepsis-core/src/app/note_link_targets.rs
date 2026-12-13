//! Resolving written note references (link ids and legacy `@<id>` mentions) against the open book:
//! where the reference leads (following merges) and what to call the note. Every reference is
//! normalised by [`note_reference_lookup_id`], so display, backlinks and clicks agree.

use std::collections::HashMap;

use crate::app::merge_redirects::resolve_note_redirect;
use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Note, NoteVisibility};
use crate::note_links::{note_reference_lookup_id, NoteLinkDisplayTarget};
use crate::search::category_privacy::CategoryPrivacyFlags;
use crate::search::first_line::first_plain_text_line;
use crate::storage::Book;

/// Shown for a note with no title and no text to borrow one from (matches the frontend's
/// `UNTITLED_DISPLAY_TITLE`).
pub const UNTITLED_NOTE_LINK_LABEL: &str = "(untitled)";

/// Titles older builds stored for a note the user never named; they count as no title (matches
/// the frontend's `PLACEHOLDER_TITLES`).
const PLACEHOLDER_NOTE_TITLES: &[&str] = &["New Note", "New Title"];

/// A label borrowed from an untitled note's first line is cut to this many characters (matches
/// the frontend's `DERIVED_TITLE_MAX_CHARS`).
const BORROWED_LABEL_MAX_CHARS: usize = 80;
const BORROWED_LABEL_ELLIPSIS: char = '…';

/// What a link to `note` is called, as the frontend's `displayTitle` names it: its title, else
/// the first line of its summary, else the first body line as plain text (markdown stripped, fence
/// lines skipped, clozes masked), else [`UNTITLED_NOTE_LINK_LABEL`]. A PIN-locked note's text is
/// ciphertext, so only its title can name it.
pub fn note_link_label(note: &Note) -> String {
    if note.is_pin_locked() {
        return title_only_note_link_label(note);
    }
    if let Some(title) = real_title(note) {
        return title.to_string();
    }
    let summary_first_line = note.summary.lines().next().unwrap_or("").trim();
    let borrowed_line = if summary_first_line.is_empty() {
        first_plain_text_line(&note.body)
    } else {
        summary_first_line.to_string()
    };
    if borrowed_line.is_empty() {
        return UNTITLED_NOTE_LINK_LABEL.to_string();
    }
    truncate_borrowed_label(&borrowed_line)
}

/// The label for a note whose text the reader must not see: its title, or
/// [`UNTITLED_NOTE_LINK_LABEL`]. Never borrows from the summary or body.
pub fn title_only_note_link_label(note: &Note) -> String {
    real_title(note)
        .map(str::to_string)
        .unwrap_or_else(|| UNTITLED_NOTE_LINK_LABEL.to_string())
}

fn real_title(note: &Note) -> Option<&str> {
    let title = note.title.trim();
    (!title.is_empty() && !PLACEHOLDER_NOTE_TITLES.contains(&title)).then_some(title)
}

fn truncate_borrowed_label(line: &str) -> String {
    if line.chars().count() <= BORROWED_LABEL_MAX_CHARS {
        return line.to_string();
    }
    let mut truncated: String = line.chars().take(BORROWED_LABEL_MAX_CHARS).collect();
    truncated.push(BORROWED_LABEL_ELLIPSIS);
    truncated
}

/// The note a reference leads to (itself, or the note it was merged into), as stored. `Ok(None)`
/// when the reference names no note or nothing exists under it. A trashed note still resolves:
/// opening it shows where the text went.
pub fn resolve_note_reference(book: &Book, note_ref: &str) -> CoreResult<Option<Note>> {
    let Some(lookup_id) = note_reference_lookup_id(note_ref) else {
        return Ok(None);
    };
    match resolve_note_redirect(book, lookup_id.as_str())? {
        Some(resolved_id) => book.store.read_note_if_exists(&resolved_id),
        None => Ok(None),
    }
}

/// The id a click on a link to `note_ref` should open (`resolve_note_link`).
pub fn resolve_note_link_target(book: &Book, note_ref: &str) -> CoreResult<Option<NoteId>> {
    Ok(resolve_note_reference(book, note_ref)?.map(|note| note.id))
}

/// A resolver for [`crate::note_links::link_note_references_for_display`] over `book`, memoised
/// per ulid so a note mentioned many times costs one lookup.
///
/// A target the default views do not show (trashed, archived, hidden directly or by category) or
/// that is PIN-locked is labelled by its title only ([`title_only_note_link_label`]): a visible
/// note linking to it must not show its body text. A lookup that fails (an unreadable file, a
/// looping merge chain) is logged and shown as unresolved, so one bad reference cannot stop the
/// rest of the note from rendering.
pub fn note_link_display_resolver(
    book: &Book,
) -> impl FnMut(&str) -> Option<NoteLinkDisplayTarget> + '_ {
    let mut resolved_by_ulid: HashMap<String, Option<NoteLinkDisplayTarget>> = HashMap::new();
    // Loaded on the first reference: most notes have none. `None` inside when it fails to load,
    // which labels every target title-only (fail closed).
    let mut category_privacy: Option<Option<CategoryPrivacyFlags>> = None;
    move |note_ref: &str| {
        let lookup_id = note_reference_lookup_id(note_ref)?;
        resolved_by_ulid
            .entry(lookup_id.ulid().to_string())
            .or_insert_with(|| {
                let category_privacy =
                    category_privacy.get_or_insert_with(|| load_category_privacy(book));
                resolve_display_target(book, note_ref, category_privacy.as_ref())
            })
            .clone()
    }
}

fn load_category_privacy(book: &Book) -> Option<CategoryPrivacyFlags> {
    category_privacy_flags(book)
        .map_err(|error| {
            tracing::warn!(
                error = %crate::log_redaction::loggable(&error),
                "category privacy could not be read; note links show titles only"
            );
        })
        .ok()
}

fn resolve_display_target(
    book: &Book,
    note_ref: &str,
    category_privacy: Option<&CategoryPrivacyFlags>,
) -> Option<NoteLinkDisplayTarget> {
    match resolve_note_reference(book, note_ref) {
        Ok(Some(note)) => {
            let reader_may_see_text = !note.is_pin_locked()
                && category_privacy.is_some_and(|privacy| {
                    privacy.note_matches_visibility(&note, NoteVisibility::Active)
                });
            let label = if reader_may_see_text {
                note_link_label(&note)
            } else {
                title_only_note_link_label(&note)
            };
            Some(NoteLinkDisplayTarget {
                note_id: note.id.as_str().to_string(),
                label,
            })
        }
        Ok(None) => None,
        Err(error) => {
            tracing::warn!(
                error = %crate::log_redaction::loggable(&error),
                "a note reference could not be resolved for display; showing it as text"
            );
            None
        }
    }
}

#[cfg(test)]
#[path = "note_link_targets_tests.rs"]
mod tests;
