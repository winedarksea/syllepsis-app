//! Resolving written note references (link ids and legacy `@<id>` mentions) against the open book,
//! for display: where the reference leads (following merges) and what to call the note.

use std::collections::HashMap;

use crate::app::merge_redirects::resolve_note_redirect;
use crate::model::Note;
use crate::note_links::outgoing::note_id_for_reference_token;
use crate::note_links::NoteLinkDisplayTarget;
use crate::storage::Book;

/// Shown for a note with no title and no text to borrow one from (matches the frontend's
/// `UNTITLED_DISPLAY_TITLE`).
pub const UNTITLED_NOTE_LINK_LABEL: &str = "(untitled)";

/// A label borrowed from an untitled note's first line is cut to this many characters (matches
/// the frontend's `DERIVED_TITLE_MAX_CHARS`).
const BORROWED_LABEL_MAX_CHARS: usize = 80;

/// Leading block markers stripped from a borrowed first line: headings, quotes, list bullets.
const BORROWED_LABEL_LEADING_MARKERS: &[char] = &['#', '>', '-', '*', '+', ' ', '\t'];

/// What a link to `note` is called: its title, else (when its text is readable) the first
/// non-empty line of its summary or body, else [`UNTITLED_NOTE_LINK_LABEL`]. A PIN-locked note's
/// text is ciphertext, so only its title can name it.
pub fn note_link_label(note: &Note) -> String {
    let title = note.title.trim();
    if !title.is_empty() {
        return title.to_string();
    }
    if note.is_pin_locked() {
        return UNTITLED_NOTE_LINK_LABEL.to_string();
    }
    note.summary
        .lines()
        .chain(note.body.lines())
        .map(|line| {
            line.trim_start_matches(BORROWED_LABEL_LEADING_MARKERS)
                .trim()
        })
        .find(|line| !line.is_empty())
        .map(truncate_borrowed_label)
        .unwrap_or_else(|| UNTITLED_NOTE_LINK_LABEL.to_string())
}

fn truncate_borrowed_label(line: &str) -> String {
    if line.chars().count() <= BORROWED_LABEL_MAX_CHARS {
        return line.to_string();
    }
    let mut truncated: String = line.chars().take(BORROWED_LABEL_MAX_CHARS).collect();
    truncated.push('…');
    truncated
}

/// A resolver for [`crate::note_links::link_note_references_for_display`] over `book`, memoised
/// per ulid so a note mentioned many times costs one lookup.
///
/// A reference resolves when its note, or the note it was merged into, still exists (a trashed
/// note counts: opening it shows where it went). A lookup that fails (an unreadable file, a
/// looping merge chain) is logged and shown as unresolved, so one bad reference cannot stop the
/// rest of the note from rendering.
pub fn note_link_display_resolver(
    book: &Book,
) -> impl FnMut(&str) -> Option<NoteLinkDisplayTarget> + '_ {
    let mut resolved_by_ulid: HashMap<String, Option<NoteLinkDisplayTarget>> = HashMap::new();
    move |note_ref: &str| {
        let note_id = note_id_for_reference_token(note_ref)?;
        resolved_by_ulid
            .entry(note_id.ulid().to_string())
            .or_insert_with(|| resolve_display_target(book, note_id.as_str()))
            .clone()
    }
}

fn resolve_display_target(book: &Book, note_id: &str) -> Option<NoteLinkDisplayTarget> {
    let lookup = resolve_note_redirect(book, note_id).and_then(|resolved| match resolved {
        Some(resolved_id) => book.store.read_note_if_exists(&resolved_id),
        None => Ok(None),
    });
    match lookup {
        Ok(Some(note)) => Some(NoteLinkDisplayTarget {
            note_id: note.id.as_str().to_string(),
            label: note_link_label(&note),
        }),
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
