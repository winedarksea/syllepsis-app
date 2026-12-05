//! Read helpers behind the localhost REST/MCP API (recent, core, by-category, by-id).
//!
//! Every helper here serves only notes that pass [`note_is_served_by_query_api`]: the same gate the
//! default search corpus applies. The API hands note content to external tools, so a note the user
//! hid, archived, trashed, excluded from search, or PIN-locked must be as invisible here as it is
//! to search — including by id, where a gated note is indistinguishable from a missing one.

use crate::app::commands::note_matches_visibility;
use crate::app::dto::NoteDto;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{classification::Priority, Note, NoteVisibility};
use crate::storage::{Book, NoteStore};

/// Whether the REST/MCP API may return `note`. Mirrors the default (`Active`) search corpus:
/// default-view visibility (not hidden/archived/trashed, not commentary) plus `Note::is_searchable`
/// (not excluded from search, not PIN-locked).
pub fn note_is_served_by_query_api(note: &Note) -> bool {
    note_matches_visibility(note, NoteVisibility::Active) && note.is_searchable()
}

fn served_notes(book: &Book) -> CoreResult<Vec<Note>> {
    Ok(book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(note_is_served_by_query_api)
        .collect())
}

/// `n` most recently updated served notes, newest first.
pub fn recent_notes(book: &Book, n: usize) -> CoreResult<Vec<NoteDto>> {
    let mut notes = served_notes(book)?;
    notes.sort_by(|a, b| b.metadata.dates.updated.cmp(&a.metadata.dates.updated));
    notes.truncate(n);
    Ok(notes.iter().map(NoteDto::from_note).collect())
}

/// All served notes with `classification.priority == Core`.
pub fn core_notes(book: &Book) -> CoreResult<Vec<NoteDto>> {
    Ok(served_notes(book)?
        .iter()
        .filter(|note| note.metadata.classification.priority == Priority::Core)
        .map(NoteDto::from_note)
        .collect())
}

/// All served notes in `category` (case-sensitive match against the note's category list).
pub fn notes_by_category(book: &Book, category: &str) -> CoreResult<Vec<NoteDto>> {
    Ok(served_notes(book)?
        .iter()
        .filter(|note| note.categories.iter().any(|c| c == category))
        .map(NoteDto::from_note)
        .collect())
}

/// The note with `id` if it exists and is served. `Ok(None)` covers a malformed id, a missing
/// note, and a gated note alike, so callers cannot leak that a private note exists.
pub fn served_note_by_id(book: &Book, id: &str) -> CoreResult<Option<NoteDto>> {
    let Ok(note_id) = NoteId::parse(id) else {
        return Ok(None);
    };
    Ok(book
        .store
        .read_note_if_exists(&note_id)?
        .filter(note_is_served_by_query_api)
        .map(|note| NoteDto::from_note(&note)))
}

#[cfg(test)]
#[path = "query_privacy_tests.rs"]
mod privacy_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::commands::{create_note, update_note};
    use crate::model::{classification::Priority, ObjectType};
    use crate::storage::Book;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        (dir, book)
    }

    #[test]
    fn recent_notes_returns_newest_first() {
        let (_dir, book) = book();
        let _a = create_note(&book, ObjectType::Note, "alpha", None).unwrap();
        let _b = create_note(&book, ObjectType::Note, "beta", None).unwrap();
        let recent = recent_notes(&book, 5).unwrap();
        // beta was created last, so it should appear first
        assert_eq!(recent[0].title, "beta");
        assert_eq!(recent[1].title, "alpha");
    }

    #[test]
    fn recent_notes_truncates_to_n() {
        let (_dir, book) = book();
        for i in 0..10 {
            create_note(&book, ObjectType::Note, &format!("note{i}"), None).unwrap();
        }
        let recent = recent_notes(&book, 3).unwrap();
        assert_eq!(recent.len(), 3);
    }

    #[test]
    fn core_notes_filters_by_priority() {
        let (_dir, book) = book();
        let mut core_note = create_note(&book, ObjectType::Note, "core", None).unwrap();
        core_note.metadata.classification.priority = Priority::Core;
        update_note(&book, core_note).unwrap();
        let _standard = create_note(&book, ObjectType::Note, "standard", None).unwrap();

        let cores = core_notes(&book).unwrap();
        assert_eq!(cores.len(), 1);
        assert_eq!(cores[0].title, "core");
    }

    #[test]
    fn notes_by_category_matches_category() {
        let (_dir, book) = book();
        let mut tagged = create_note(&book, ObjectType::Note, "tagged", None).unwrap();
        tagged.categories = vec!["science".into()];
        update_note(&book, tagged).unwrap();
        let _other = create_note(&book, ObjectType::Note, "other", None).unwrap();

        let results = notes_by_category(&book, "science").unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "tagged");

        let none = notes_by_category(&book, "nonexistent").unwrap();
        assert!(none.is_empty());
    }
}
