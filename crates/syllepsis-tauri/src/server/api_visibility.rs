//! What the search API would serve from the open book, for the Settings panel: how many notes
//! clients can see and how many are withheld, by reason. Uses the same gate every route applies
//! ([`CategoryPrivacyFlags::note_is_searchable_by_default`]), so the counts cannot disagree with
//! what is actually served.

use serde::Serialize;

use syllepsis_core::{
    app::search::category_privacy_flags,
    error::CoreResult,
    model::Note,
    search::CategoryPrivacyFlags,
    storage::{Book, NoteStore},
};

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

/// Reads every note: run on a worker.
pub(crate) fn search_api_book_visibility(book: &Book) -> CoreResult<SearchApiBookVisibility> {
    let category_privacy = category_privacy_flags(book)?;
    let mut visibility = SearchApiBookVisibility {
        book_name: book.metadata.name.clone(),
        ..Default::default()
    };
    for note in book.store.read_all_notes()? {
        let counter = match withheld_reason(&note, &category_privacy) {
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
    Ok(visibility)
}
