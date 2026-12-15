//! Question files: `_review/open_questions/{id}.json`, one per question, so two devices adding
//! questions never touch the same file. The id is the file stem: a fresh ulid, or for a sync
//! conflict copy `{ulid}.{marker}-{hash}`. A conflict copy thus shows as a question of its own,
//! and neither device's wording is lost without the user seeing it.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::OpenQuestionSideRequest;
use crate::error::{CoreError, CoreResult};
use crate::id::{is_valid_ulid, NoteId};
use crate::storage::{layout, write_atomic, Book};

const QUESTION_FILE_SUFFIX: &str = ".json";

/// The contents of a question file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct StoredOpenQuestion {
    /// The file stem, never read from the contents: a conflict copy holds the original's bytes.
    #[serde(skip)]
    pub id: String,
    pub notes: [StoredQuestionSide; 2],
    pub text: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<DateTime<Utc>>,
    /// Keys a newer build wrote, kept on rewrite.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct StoredQuestionSide {
    pub note_id: NoteId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_slug: Option<String>,
}

impl StoredQuestionSide {
    pub fn from_request(request: &OpenQuestionSideRequest) -> CoreResult<Self> {
        Ok(StoredQuestionSide {
            note_id: NoteId::parse(&request.note_id)?,
            heading_slug: request
                .heading_slug
                .as_deref()
                .map(str::trim)
                .filter(|slug| !slug.is_empty())
                .map(str::to_string),
        })
    }
}

/// A file in the questions folder: its path, name-derived id (`None` for a name no question has),
/// and bytes. A failed read is kept per file: the list can leave that one out, while a PIN lock
/// must not go ahead past it.
pub(super) struct QuestionFile {
    pub path: std::path::PathBuf,
    pub id: Option<String>,
    pub bytes: std::io::Result<Vec<u8>>,
}

impl QuestionFile {
    pub fn bytes(&self) -> CoreResult<&[u8]> {
        match &self.bytes {
            Ok(bytes) => Ok(bytes),
            Err(error) => Err(std::io::Error::new(error.kind(), error.to_string()).into()),
        }
    }

    pub fn parse(&self) -> CoreResult<StoredOpenQuestion> {
        let mut question: StoredOpenQuestion = serde_json::from_slice(self.bytes()?)?;
        question.id = self.id.clone().unwrap_or_default();
        Ok(question)
    }
}

/// Every file in the folder, question or not: privacy clean-up must look at all of them. One that
/// disappears while the folder is read (a sync or another window deleted it) is absent.
pub(super) fn read_all_question_files(book: &Book) -> CoreResult<Vec<QuestionFile>> {
    let entries = match std::fs::read_dir(layout::open_questions_dir(&book.root)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        match entry.file_type() {
            Ok(file_type) if !file_type.is_file() => continue,
            _ => {}
        }
        let bytes = match std::fs::read(entry.path()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            bytes => bytes,
        };
        files.push(QuestionFile {
            id: entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(QUESTION_FILE_SUFFIX))
                .filter(|stem| is_question_id(stem))
                .map(str::to_string),
            bytes,
            path: entry.path(),
        });
    }
    Ok(files)
}

/// Every readable question. One damaged synced file must not hide the others, so it is skipped
/// with a warning and left on disk.
pub(super) fn read_all_questions(book: &Book) -> CoreResult<Vec<StoredOpenQuestion>> {
    Ok(read_all_question_files(book)?
        .into_iter()
        .filter(|file| file.id.is_some())
        .filter_map(|file| match file.parse() {
            Ok(question) => Some(question),
            Err(error) => {
                tracing::warn!(
                    file = %crate::log_redaction::loggable_file_name(&file.path),
                    error = %crate::log_redaction::loggable(&error),
                    "ignoring an unreadable open question"
                );
                None
            }
        })
        .collect())
}

pub(super) fn read_question(book: &Book, id: &str) -> CoreResult<Option<StoredOpenQuestion>> {
    let path = question_path(book, id)?;
    match std::fs::read(&path) {
        Ok(bytes) => QuestionFile {
            path,
            id: Some(id.to_string()),
            bytes: Ok(bytes),
        }
        .parse()
        .map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn write_question(book: &Book, question: &StoredOpenQuestion) -> CoreResult<()> {
    write_atomic(
        &question_path(book, &question.id)?,
        &serde_json::to_vec_pretty(question)?,
    )
}

pub(super) fn delete_question_file(book: &Book, id: &str) -> CoreResult<()> {
    match std::fs::remove_file(question_path(book, id)?) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// The id comes from the client, so it is checked before it becomes a path.
fn question_path(book: &Book, id: &str) -> CoreResult<std::path::PathBuf> {
    layout::validate_single_path_component_name(id, "open question id")?;
    if !is_question_id(id) {
        return Err(CoreError::InvalidId(format!("not an open question: {id}")));
    }
    Ok(layout::open_questions_dir(&book.root).join(format!("{id}{QUESTION_FILE_SUFFIX}")))
}

/// A ulid, alone or followed by a conflict copy's `.{marker}-{hash}`.
fn is_question_id(stem: &str) -> bool {
    is_valid_ulid(stem.split_once('.').map_or(stem, |(ulid, _)| ulid))
}
