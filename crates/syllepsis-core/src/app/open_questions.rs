//! Open questions: "these two notes disagree; settle it later". A question names two notes (and
//! optionally a heading in each), holds the user's wording, and stays until it is resolved or
//! deleted. It never touches the notes, their text or the book order.
//!
//! Stored one synced file each under `_review/open_questions/` ([`storage`]); a git publish
//! withholds all of `_review/`. Unlike a dismissal, a question is free text that may quote either
//! note, so its visibility follows theirs:
//!
//! - A note outside the default search corpus (hidden, archived, search-excluded, withheld by a
//!   category, PIN-locked, trashed) takes its questions out of every answer here, as if they did
//!   not exist. The file stays, so the question returns when the note does (un-hidden, restored).
//! - A merged note leads to its merge target, through public merges only.
//! - PIN-locking a note, or deleting it for good, deletes its questions ([`cleanup`]): they are
//!   plaintext and synced, and may hold what was just sealed or deleted.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::app::duplicate_review::note_is_reviewable;
use crate::app::merge_redirects::resolve_note_redirect_through_public_merges;
use crate::app::note_link_targets::note_link_label;
use crate::app::search::category_privacy_flags;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::search::CategoryPrivacyFlags;
use crate::storage::Book;

mod cleanup;
mod storage;

pub use cleanup::{
    delete_open_questions_about_pin_locked_notes, sync_pass_may_need_question_cleanup,
};
pub(crate) use cleanup::{
    delete_open_questions_before_note_deletion, delete_open_questions_before_pin_lock,
    refuse_pin_lock_with_uncheckable_questions, restore_deleted_open_questions,
};
use storage::{StoredOpenQuestion, StoredQuestionSide};

/// Longest question text accepted. Room for a question with two quoted passages, while keeping
/// this from becoming a place for notes (it has no history, search or encryption).
pub const OPEN_QUESTION_TEXT_MAX_CHARS: usize = 4_000;

/// A question about two notes, as the UI shows it. Both notes are visible to the user right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OpenQuestion {
    pub id: String,
    pub first: OpenQuestionSide,
    pub second: OpenQuestionSide,
    pub text: String,
    pub created_at: DateTime<Utc>,
    /// When the text was last changed (the creation time until then).
    pub updated_at: DateTime<Utc>,
    /// Set while the question is resolved; `None` means open.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub resolved_at: Option<DateTime<Utc>>,
}

/// One of the two notes. After the two were merged together, both sides name the same note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OpenQuestionSide {
    /// The note to open: the one asked about, or the note it was merged into since.
    pub note_id: String,
    /// The note's display title (its first line when untitled).
    pub title: String,
    /// Heading the question is about. It may have been renamed or removed since.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub heading_slug: Option<String>,
    /// The note the question was asked about, when it has since been merged into `note_id`.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub merged_from_note_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CreateOpenQuestionRequest {
    pub first: OpenQuestionSideRequest,
    pub second: OpenQuestionSideRequest,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OpenQuestionSideRequest {
    pub note_id: String,
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub heading_slug: Option<String>,
}

/// Every question, open and resolved, whose two notes are visible; newest first. One that cannot
/// be read, or whose notes cannot be checked, is left out with a warning.
pub fn list_open_questions(book: &Book) -> CoreResult<Vec<OpenQuestion>> {
    let category_privacy = category_privacy_flags(book)?;
    let mut questions = Vec::new();
    for stored in storage::read_all_questions(book)? {
        match visible_question(book, &category_privacy, &stored) {
            Ok(Some(question)) => questions.push(question),
            Ok(None) => {}
            Err(error) => tracing::warn!(
                error = %crate::log_redaction::loggable(&error),
                "leaving out an open question whose notes could not be checked"
            ),
        }
    }
    questions.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    Ok(questions)
}

/// Save a new question. A note the user cannot currently see in search is refused as not found.
pub fn create_open_question(
    book: &Book,
    request: CreateOpenQuestionRequest,
) -> CoreResult<OpenQuestion> {
    let text = checked_question_text(&request.text)?;
    let notes = [
        StoredQuestionSide::from_request(&request.first)?,
        StoredQuestionSide::from_request(&request.second)?,
    ];
    if notes[0].note_id.same_identity(&notes[1].note_id) {
        return Err(CoreError::InvalidBook(
            "a question needs two different notes".to_string(),
        ));
    }
    let category_privacy = category_privacy_flags(book)?;
    for side in &notes {
        // Asked about the note itself, never about what it was merged into: the caller is
        // looking at two notes that exist now.
        let asked_about = book.store.read_note_if_exists(&side.note_id)?;
        if !asked_about.is_some_and(|note| note_is_reviewable(&category_privacy, &note)) {
            return Err(note_not_available(&side.note_id));
        }
    }
    let now = Utc::now();
    let stored = StoredOpenQuestion {
        id: crate::id::next_ulid(),
        notes,
        text,
        created_at: now,
        updated_at: now,
        resolved_at: None,
        extra: Default::default(),
    };
    // Built before the write, so nothing can fail after it and invite a second, duplicate create.
    let shown = visible_question(book, &category_privacy, &stored)?
        .ok_or_else(|| question_not_found(&stored.id))?;
    storage::write_question(book, &stored)?;
    Ok(shown)
}

/// Reword a question. Its open or resolved state is kept.
pub fn update_open_question_text(book: &Book, id: &str, text: &str) -> CoreResult<OpenQuestion> {
    let text = checked_question_text(text)?;
    change_visible_question(book, id, |question| {
        if question.text != text {
            question.text = text;
            question.updated_at = Utc::now();
        }
    })
}

/// Mark a question resolved; one already resolved keeps its first date.
pub fn resolve_open_question(book: &Book, id: &str) -> CoreResult<OpenQuestion> {
    change_visible_question(book, id, |question| {
        question.resolved_at.get_or_insert_with(Utc::now);
    })
}

/// Make a resolved question open again.
pub fn reopen_open_question(book: &Book, id: &str) -> CoreResult<OpenQuestion> {
    change_visible_question(book, id, |question| question.resolved_at = None)
}

/// Delete a question for good. The two notes are not touched.
pub fn delete_open_question(book: &Book, id: &str) -> CoreResult<()> {
    let (stored, _) = read_visible_question(book, id)?;
    storage::delete_question_file(book, &stored.id)
}

fn change_visible_question(
    book: &Book,
    id: &str,
    change: impl FnOnce(&mut StoredOpenQuestion),
) -> CoreResult<OpenQuestion> {
    let (stored, shown) = read_visible_question(book, id)?;
    let mut changed = stored.clone();
    change(&mut changed);
    if changed != stored {
        storage::write_question(book, &changed)?;
    }
    Ok(OpenQuestion {
        text: changed.text,
        updated_at: changed.updated_at,
        resolved_at: changed.resolved_at,
        ..shown
    })
}

/// The question under `id`, refused as not found when it, or either of its notes, is not visible:
/// the answer must not tell a withheld question from a deleted one.
fn read_visible_question(book: &Book, id: &str) -> CoreResult<(StoredOpenQuestion, OpenQuestion)> {
    let stored = storage::read_question(book, id)?.ok_or_else(|| question_not_found(id))?;
    let category_privacy = category_privacy_flags(book)?;
    let shown = visible_question(book, &category_privacy, &stored)?
        .ok_or_else(|| question_not_found(id))?;
    Ok((stored, shown))
}

fn visible_question(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
    stored: &StoredOpenQuestion,
) -> CoreResult<Option<OpenQuestion>> {
    let [first, second] = &stored.notes;
    let Some(first) = visible_side(book, category_privacy, first)? else {
        return Ok(None);
    };
    let Some(second) = visible_side(book, category_privacy, second)? else {
        return Ok(None);
    };
    Ok(Some(OpenQuestion {
        id: stored.id.clone(),
        first,
        second,
        text: stored.text.clone(),
        created_at: stored.created_at,
        updated_at: stored.updated_at,
        resolved_at: stored.resolved_at,
    }))
}

fn visible_side(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
    side: &StoredQuestionSide,
) -> CoreResult<Option<OpenQuestionSide>> {
    let Some(current_id) =
        resolve_note_redirect_through_public_merges(book, category_privacy, side.note_id.as_str())?
    else {
        return Ok(None);
    };
    let note = book.store.read_note_if_exists(&current_id)?;
    Ok(note
        .filter(|note| note_is_reviewable(category_privacy, note))
        .map(|note| OpenQuestionSide {
            title: note_link_label(&note),
            heading_slug: side.heading_slug.clone(),
            merged_from_note_id: (!note.id.same_identity(&side.note_id))
                .then(|| side.note_id.to_string()),
            note_id: note.id.to_string(),
        }))
}

fn checked_question_text(text: &str) -> CoreResult<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidBook(
            "write the question before saving it".to_string(),
        ));
    }
    if trimmed.chars().count() > OPEN_QUESTION_TEXT_MAX_CHARS {
        return Err(CoreError::InvalidBook(format!(
            "a question can be at most {OPEN_QUESTION_TEXT_MAX_CHARS} characters long"
        )));
    }
    Ok(trimmed.to_string())
}

fn note_not_available(note_id: &NoteId) -> CoreError {
    CoreError::NotFound(format!("note {note_id} is not available for a question"))
}

fn question_not_found(id: &str) -> CoreError {
    CoreError::NotFound(format!("there is no open question {id}"))
}

#[cfg(test)]
mod cleanup_tests;
#[cfg(test)]
#[path = "open_questions_tests.rs"]
mod tests;
