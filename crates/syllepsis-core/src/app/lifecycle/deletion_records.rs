//! What every permanent deletion of a note settles first, while the note's file still exists: the
//! trash purge, `delete_note` and the immediate image deletion must leave the same records behind.

use chrono::{DateTime, Utc};

use crate::app::merge_redirects::write_purged_merge_redirect;
use crate::app::open_questions::delete_open_questions_before_note_deletion;
use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::Note;
use crate::pinlock::sidecar_hygiene::purge_duplicate_dismissals;
use crate::search::CategoryPrivacyFlags;
use crate::storage::Book;

/// The category privacy [`settle_records_before_note_deletion`] needs for these notes: it records
/// whether a merged note was private, so without a merged one the category scan is skipped.
pub(crate) fn category_privacy_for_deletion(
    book: &Book,
    notes: &[Note],
) -> CoreResult<Option<CategoryPrivacyFlags>> {
    notes
        .iter()
        .any(|note| note.metadata.lifecycle.merged_into.is_some())
        .then(|| category_privacy_flags(book))
        .transpose()
}

/// Leave a redirect for a merged note, then delete its duplicate dismissals and the open questions
/// that may not outlive it. Called before the delete: a failure then leaves the note intact (only
/// these records touched), never a deleted note reported as an error.
pub(crate) fn settle_records_before_note_deletion(
    book: &Book,
    note: &Note,
    category_privacy: Option<&CategoryPrivacyFlags>,
    now: DateTime<Utc>,
) -> CoreResult<()> {
    if let Some(category_privacy) = category_privacy {
        write_purged_merge_redirect(book, note, category_privacy, now)?;
    }
    purge_duplicate_dismissals(book, &note.id)?;
    delete_open_questions_before_note_deletion(book, note, category_privacy)
}
