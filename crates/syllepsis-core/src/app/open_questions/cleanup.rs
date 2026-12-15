//! Deleting questions whose text may no longer be kept: after a note is PIN-locked (the question
//! is plaintext, synced, and may quote it) or deleted for good. Matching follows merges, so a
//! question asked about a note since merged into the sealed one goes too.

use super::storage::{read_all_question_files, QuestionFile, StoredOpenQuestion};
use crate::app::merge_redirects::{merged_note_is_private, resolve_note_redirect};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::Note;
use crate::search::CategoryPrivacyFlags;
use crate::storage::{write_atomic, Book};

/// A question file taken away, kept in memory so a lock that then fails can put it back.
pub(crate) struct DeletedOpenQuestion {
    path: std::path::PathBuf,
    bytes: Vec<u8>,
}

/// Delete every question about `note_id`. Call it while the note's file (and any redirect to it)
/// still exists, since merges are followed through them.
pub(crate) fn delete_open_questions_about(
    book: &Book,
    note_id: &NoteId,
) -> CoreResult<Vec<DeletedOpenQuestion>> {
    delete_question_files(book, |file| match file.parse() {
        Ok(question) => question_is_about(book, &question, note_id),
        // What it says about which note is unknown; naming this one is enough to not keep it.
        Err(_) => String::from_utf8_lossy(&file.bytes).contains(note_id.ulid()),
    })
}

/// [`delete_open_questions_about`] for a note the trash purge is about to delete. A note merged
/// into one that still exists keeps its questions (they lead there through the redirect the purge
/// writes), unless it was private: its questions could then never be shown again.
pub(crate) fn delete_open_questions_about_purged_note(
    book: &Book,
    note: &Note,
    category_privacy: Option<&CategoryPrivacyFlags>,
) -> CoreResult<()> {
    let leads_to_another_note = note.metadata.lifecycle.merged_into.is_some()
        && resolve_note_redirect(book, note.id.as_str())
            .ok()
            .flatten()
            .is_some_and(|resolved| !resolved.same_identity(&note.id));
    let was_public = category_privacy.is_some_and(|privacy| !merged_note_is_private(privacy, note));
    if leads_to_another_note && was_public {
        return Ok(());
    }
    delete_open_questions_about(book, &note.id).map(|_| ())
}

/// Delete questions naming a note that is PIN-locked now. Locking already does this on the device
/// where it happens; a sync can bring back, or newly bring in, a question written on another
/// device before it knew. They are never shown meanwhile. Returns how many were deleted.
pub fn delete_open_questions_about_pin_locked_notes(book: &Book) -> CoreResult<usize> {
    let names_pin_locked_note = |question: &StoredOpenQuestion| {
        question.notes.iter().any(|side| {
            let resolved = resolve_note_redirect(book, side.note_id.as_str())
                .ok()
                .flatten();
            [Some(side.note_id.clone()), resolved]
                .into_iter()
                .flatten()
                // An unreadable note is left for a later pass: whether it is locked is unknown.
                .filter_map(|id| book.store.read_note_if_exists(&id).ok().flatten())
                .any(|note| note.is_pin_locked())
        })
    };
    let deleted = delete_question_files(book, |file| {
        file.parse()
            .is_ok_and(|question| names_pin_locked_note(&question))
    })?;
    Ok(deleted.len())
}

/// Put deleted questions back, after the change they were deleted for failed. Best effort: the
/// caller is already returning that failure.
pub(crate) fn restore_deleted_open_questions(deleted: Vec<DeletedOpenQuestion>) {
    for question in deleted {
        if let Err(error) = write_atomic(&question.path, &question.bytes) {
            tracing::warn!(
                error = %crate::log_redaction::loggable(&error),
                "an open question could not be put back after a failed lock"
            );
        }
    }
}

fn question_is_about(book: &Book, question: &StoredOpenQuestion, note_id: &NoteId) -> bool {
    question.notes.iter().any(|side| {
        side.note_id.same_identity(note_id)
            // A chain that cannot be followed leads nowhere, so not to this note either.
            || resolve_note_redirect(book, side.note_id.as_str())
                .ok()
                .flatten()
                .is_some_and(|resolved| resolved.same_identity(note_id))
    })
}

fn delete_question_files(
    book: &Book,
    should_delete: impl Fn(&QuestionFile) -> bool,
) -> CoreResult<Vec<DeletedOpenQuestion>> {
    let mut deleted = Vec::new();
    for file in read_all_question_files(book)? {
        if !should_delete(&file) {
            continue;
        }
        match std::fs::remove_file(&file.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                restore_deleted_open_questions(deleted);
                return Err(error.into());
            }
        }
        deleted.push(DeletedOpenQuestion {
            path: file.path,
            bytes: file.bytes,
        });
    }
    Ok(deleted)
}
