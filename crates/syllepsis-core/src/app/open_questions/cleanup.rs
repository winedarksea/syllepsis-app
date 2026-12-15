//! Deleting questions whose text may no longer be kept: after a note is PIN-locked (the question
//! is plaintext, synced, and may quote it) or deleted for good. A question is about a note when
//! either of its sides is that note or was merged, over any number of merges, into or through it:
//! each note along the way held the text the question was asked about.
//!
//! A question whose note is simply absent, with no redirect, is kept: the note may not have synced
//! to this device yet, and a deletion here would take the question from every device. It is never
//! shown meanwhile.

use std::sync::LazyLock;

use regex::Regex;

use super::storage::{read_all_question_files, QuestionFile};
use crate::app::merge_redirects::{
    merged_note_is_private, notes_along_merge_redirects, resolve_note_redirect,
};
use crate::error::{CoreError, CoreResult};
use crate::id::{is_valid_ulid, NoteId};
use crate::model::{Note, ObjectType};
use crate::search::CategoryPrivacyFlags;
use crate::storage::{layout, write_atomic, Book};
use crate::sync::SyncReport;

/// Candidate ulids in a file that cannot be parsed as a question.
static ULID_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9a-z]{26}").expect("ulid token regex"));

/// A question file taken away, kept in memory so a lock that then fails can put it back.
pub(crate) struct DeletedOpenQuestion {
    path: std::path::PathBuf,
    bytes: Vec<u8>,
}

/// Whether one question file is about the note at hand.
enum QuestionMatch {
    Yes,
    No,
    /// It may be: a note along its merges cannot be read.
    Unknown(CoreError),
}

/// Delete every question about `note_id` before it is PIN-locked. Nothing is deleted, and the lock
/// must not go ahead, when a question cannot be read or checked: it may hold the note's text.
pub(crate) fn delete_open_questions_before_pin_lock(
    book: &Book,
    note_id: &NoteId,
) -> CoreResult<Vec<DeletedOpenQuestion>> {
    delete_question_files(questions_to_delete_for_pin_lock(book, note_id)?)
}

/// The refusal of [`delete_open_questions_before_pin_lock`] alone, for before the lock's first
/// write: a refusal then leaves nothing half sealed.
pub(crate) fn refuse_pin_lock_with_uncheckable_questions(
    book: &Book,
    note_id: &NoteId,
) -> CoreResult<()> {
    questions_to_delete_for_pin_lock(book, note_id).map(|_| ())
}

fn questions_to_delete_for_pin_lock(
    book: &Book,
    note_id: &NoteId,
) -> CoreResult<Vec<QuestionFile>> {
    let mut about_note = Vec::new();
    for file in read_all_question_files(book)? {
        match match_question_to_note(book, &file, note_id) {
            QuestionMatch::Yes => about_note.push(file),
            QuestionMatch::No => {}
            QuestionMatch::Unknown(error) => return Err(uncheckable_question(&file, &error)),
        }
    }
    Ok(about_note)
}

/// Delete the questions of a note that is about to be deleted for good, while its file (and any
/// redirect to it) still exists. A note merged into one that still exists keeps its questions
/// (they lead there through the redirect written beside this), unless it was private: its
/// questions could then never be shown again. `category_privacy` is needed only for a merged note;
/// without it the note counts as private.
///
/// A question that cannot be checked is kept with a warning: an unreadable note elsewhere must not
/// stop the user's deletion, and that question is not shown either.
pub(crate) fn delete_open_questions_before_note_deletion(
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
    let mut about_note = Vec::new();
    for file in read_all_question_files(book)? {
        match match_question_to_note(book, &file, &note.id) {
            QuestionMatch::Yes => about_note.push(file),
            QuestionMatch::No => {}
            QuestionMatch::Unknown(error) => tracing::warn!(
                file = %crate::log_redaction::loggable_file_name(&file.path),
                error = %crate::log_redaction::loggable(&error),
                "keeping an open question that could not be checked before a note was deleted"
            ),
        }
    }
    delete_question_files(about_note).map(|_| ())
}

/// Delete questions about a note that is PIN-locked now. Locking already does this on the device
/// where it happens; a sync can bring back, or newly bring in, a question written on another
/// device before it knew. They are never shown meanwhile. A question that cannot be checked is
/// left for a later run. Returns how many were deleted.
pub fn delete_open_questions_about_pin_locked_notes(book: &Book) -> CoreResult<usize> {
    let about_locked_note = read_all_question_files(book)?
        .into_iter()
        .filter(|file| question_is_about_a_pin_locked_note(book, file))
        .collect();
    Ok(delete_question_files(about_locked_note)?.len())
}

/// Whether `report`'s pass may have left a question about a PIN-locked note here: it brought in a
/// question, a note (whose lock may just have arrived), or a redirect (which may link the two).
pub fn sync_pass_may_need_question_cleanup(report: &SyncReport) -> bool {
    let questions_prefix = format!("{}/{}/", layout::REVIEW_DIR, layout::OPEN_QUESTIONS_SUBDIR);
    let redirects_prefix = format!("{}/", layout::REDIRECTS_DIR);
    report
        .pulled
        .iter()
        .chain(&report.merged)
        .chain(&report.conflicted)
        .any(|path| {
            path.starts_with(&questions_prefix)
                || path.starts_with(&redirects_prefix)
                || crate::sync::is_note_md(path)
        })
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

fn match_question_to_note(book: &Book, file: &QuestionFile, note_id: &NoteId) -> QuestionMatch {
    let named_notes = match notes_named_by(file) {
        Ok(named_notes) => named_notes,
        Err(error) => return QuestionMatch::Unknown(error),
    };
    let mut unknown = None;
    for named in &named_notes {
        let (along_the_way, followed_to_the_end) = notes_along_merge_redirects(book, named);
        if along_the_way.iter().any(|hop| hop.same_identity(note_id)) {
            return QuestionMatch::Yes;
        }
        unknown = unknown.or(followed_to_the_end.err());
    }
    unknown.map_or(QuestionMatch::No, QuestionMatch::Unknown)
}

fn question_is_about_a_pin_locked_note(book: &Book, file: &QuestionFile) -> bool {
    notes_named_by(file).is_ok_and(|named_notes| {
        named_notes
            .iter()
            .flat_map(|named| notes_along_merge_redirects(book, named).0)
            .filter_map(|id| book.store.read_note_if_exists(&id).ok().flatten())
            .any(|note| note.is_pin_locked())
    })
}

/// The notes a question file names. One that is damaged still holds text, so every ulid in it
/// counts. An error means the file's contents are unknown.
fn notes_named_by(file: &QuestionFile) -> CoreResult<Vec<NoteId>> {
    let bytes = file.bytes()?;
    Ok(match file.parse() {
        Ok(question) => question.notes.map(|side| side.note_id).to_vec(),
        Err(_) => ULID_TOKEN_RE
            .find_iter(&String::from_utf8_lossy(bytes))
            .filter(|token| is_valid_ulid(token.as_str()))
            // Notes resolve by their ulid alone, so the prefix and slug do not matter.
            .map(|token| NoteId::with_ulid(ObjectType::Note.id_prefix(), "", token.as_str()))
            .collect(),
    })
}

fn uncheckable_question(file: &QuestionFile, error: &CoreError) -> CoreError {
    CoreError::PinLock(format!(
        "the note was not locked: the open question file {}/{}/{} may quote it but could not be \
         checked ({error}); fix the cause or delete that file, then try again",
        layout::REVIEW_DIR,
        layout::OPEN_QUESTIONS_SUBDIR,
        file.path.file_name().unwrap_or_default().to_string_lossy()
    ))
}

/// All or none: when one cannot be deleted, the ones already gone are put back.
fn delete_question_files(files: Vec<QuestionFile>) -> CoreResult<Vec<DeletedOpenQuestion>> {
    let mut deleted = Vec::new();
    for file in files {
        match std::fs::remove_file(&file.path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                restore_deleted_open_questions(deleted);
                return Err(error.into());
            }
        }
        if let Ok(bytes) = file.bytes {
            deleted.push(DeletedOpenQuestion {
                path: file.path,
                bytes,
            });
        }
    }
    Ok(deleted)
}
