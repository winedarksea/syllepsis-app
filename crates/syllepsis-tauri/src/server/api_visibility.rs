//! What the search API would serve from the open book, for the Settings panel: how many notes
//! clients can see and how many are withheld, by reason. Uses the same gate every route applies
//! ([`CategoryPrivacyFlags::note_is_searchable_by_default`]), so the counts cannot disagree with
//! what is actually served.
//!
//! The note scan runs with the book mutex released: the panel opens on every Settings visit, and
//! holding the lock through a whole-book read stalled saves and note switches on large books.

use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;

use syllepsis_core::{
    app::search::category_privacy_flags,
    error::CoreResult,
    model::Note,
    search::CategoryPrivacyFlags,
    storage::{Book, FsNoteStore, NoteStore},
};

use crate::book_lock::{lock_book, OffLockQueryError};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchApiBookVisibility {
    pub book_name: String,
    pub served_note_count: usize,
    /// Withheld notes, each counted once under the first reason that applies, in field order.
    pub withheld_pin_locked_count: usize,
    pub withheld_excluded_from_search_count: usize,
    /// In a category that hides its notes or excludes them from search.
    pub withheld_by_category_count: usize,
    /// Archived, hidden or in the trash.
    pub withheld_archived_hidden_or_trashed_count: usize,
}

enum WithheldReason {
    PinLocked,
    ExcludedFromSearch,
    ByCategory,
    ArchivedHiddenOrTrashed,
}

fn withheld_reason(note: &Note, category_privacy: &CategoryPrivacyFlags) -> Option<WithheldReason> {
    if category_privacy.note_is_searchable_by_default(note) {
        return None;
    }
    Some(if note.is_pin_locked() {
        WithheldReason::PinLocked
    } else if note.metadata.lifecycle.exclude_from_search {
        WithheldReason::ExcludedFromSearch
    } else if category_privacy.hides_note(note) || category_privacy.excludes_note_from_search(note)
    {
        WithheldReason::ByCategory
    } else {
        WithheldReason::ArchivedHiddenOrTrashed
    })
}

/// Counts `notes` by what the API would do with each, under `category_privacy`.
fn count_search_api_visibility(
    book_name: String,
    notes: &[Note],
    category_privacy: &CategoryPrivacyFlags,
) -> SearchApiBookVisibility {
    let mut visibility = SearchApiBookVisibility {
        book_name,
        ..Default::default()
    };
    for note in notes {
        let counter = match withheld_reason(note, category_privacy) {
            None => &mut visibility.served_note_count,
            Some(WithheldReason::PinLocked) => &mut visibility.withheld_pin_locked_count,
            Some(WithheldReason::ExcludedFromSearch) => {
                &mut visibility.withheld_excluded_from_search_count
            }
            Some(WithheldReason::ByCategory) => &mut visibility.withheld_by_category_count,
            Some(WithheldReason::ArchivedHiddenOrTrashed) => {
                &mut visibility.withheld_archived_hidden_or_trashed_count
            }
        };
        *counter += 1;
    }
    visibility
}

/// Reads the notes under `book_root` through a private, read-only store, so the open book's
/// store (and its mutex) is not involved. Opening a store only scans and parses files: it writes
/// nothing, so a concurrent save is never at risk.
pub(crate) fn read_all_notes_without_the_book_lock(book_root: &Path) -> CoreResult<Vec<Note>> {
    FsNoteStore::open(book_root)?.read_all_notes()
}

/// Visibility of the open book: book name and category flags under the lock, the note scan
/// (`read_all_notes_at`, injected for tests) unlocked, then a re-check that the same book is
/// still open so another book's counts are never reported under this one's name.
/// Blocking: run on a worker.
pub(crate) fn search_api_book_visibility_off_lock(
    book_mutex: &Mutex<Option<Book>>,
    read_all_notes_at: impl FnOnce(&Path) -> CoreResult<Vec<Note>>,
) -> Result<SearchApiBookVisibility, OffLockQueryError> {
    let (book_root, book_name, category_privacy) = {
        let guard = lock_book(book_mutex);
        let book = guard.as_ref().ok_or(OffLockQueryError::NoBookOpen)?;
        (
            book.root.clone(),
            book.metadata.name.clone(),
            category_privacy_flags(book).map_err(OffLockQueryError::failed)?,
        )
    };
    let notes = read_all_notes_at(&book_root).map_err(OffLockQueryError::failed)?;
    let still_open_root = lock_book(book_mutex)
        .as_ref()
        .map(|book| book.root.clone())
        .ok_or(OffLockQueryError::NoBookOpen)?;
    if still_open_root != book_root {
        return Err(OffLockQueryError::BookChanged);
    }
    Ok(count_search_api_visibility(
        book_name,
        &notes,
        &category_privacy,
    ))
}
