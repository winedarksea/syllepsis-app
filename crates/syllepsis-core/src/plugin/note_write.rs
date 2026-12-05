//! The note-write host API: the small, stable surface a plugin uses to *change notes*.
//!
//! Per the design, a plugin never touches Loro or the filesystem directly. It hands the host a
//! high-level intent — "create this note", "replace this note's body" — and the host applies it
//! through the same [`crate::app::commands`] paths the UI uses, so the change flows into the CRDT
//! sidecar at sync time exactly like a normal edit. This milestone implements the two operations
//! the contract needs; fine-grained text-diff / JSON-op translation into Loro is deferred until a
//! plugin actually needs it.
//!
//! These are plain functions over a [`Book`] so they are unit-testable without a WASM runtime; the
//! `extism` host-function wiring in [`super::host`] is a thin shim that decodes the call and
//! forwards here.

use serde::{Deserialize, Serialize};

use crate::app::commands;
use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::model::ObjectType;
use crate::storage::Book;

/// A plugin's request to create a new note (the JSON payload of the `create_note` host function).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateNoteInput {
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub categories: Vec<String>,
    /// Object type id prefix (e.g. `"note"`, `"table"`); defaults to a plain note.
    #[serde(default)]
    pub object_type: Option<String>,
}

/// Create a note from a plugin request and return its id. Routes through
/// [`commands::create_note`] / [`commands::update_note`] so category declaration, inline-tag
/// folding, and timestamps behave identically to a UI-created note.
pub fn create_note(book: &Book, input: &CreateNoteInput) -> CoreResult<String> {
    let object_type = input
        .object_type
        .as_deref()
        .and_then(ObjectType::from_id_prefix)
        .unwrap_or(ObjectType::Note);
    let created = commands::create_note(book, object_type, &input.title, None)?;
    let updated = commands::update_note(
        book,
        NoteDto {
            body: input.body.clone(),
            summary: input.summary.clone(),
            categories: input.categories.clone(),
            ..created
        },
    )?;
    Ok(updated.id)
}

/// Replace a note's body wholesale. Routes through [`commands::update_note`], so a lifecycle-locked
/// note is still protected and the change is picked up by sync.
///
/// PIN-locked notes are refused outright: the DTO from `get_note` carries the note's own
/// `encryption` metadata, which satisfies `update_note`'s key check, so the plugin's plaintext
/// would overwrite the ciphertext. Plugins never hold the book key, so they can never write one.
pub fn replace_body(book: &Book, note_id: &str, body: &str) -> CoreResult<()> {
    let current = commands::get_note(book, note_id)?;
    if current.pin_locked {
        return Err(CoreError::PinLock(format!(
            "plugins cannot replace the body of PIN-locked note {note_id}"
        )));
    }
    commands::update_note(
        book,
        NoteDto {
            body: body.to_string(),
            ..current
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::NoteStore;
    use tempfile::tempdir;

    fn book() -> (tempfile::TempDir, Book) {
        let dir = tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Book").unwrap();
        (dir, book)
    }

    #[test]
    fn create_note_persists_body_and_categories() {
        let (_dir, book) = book();
        let id = create_note(
            &book,
            &CreateNoteInput {
                title: "From plugin".to_string(),
                body: "Extracted text.".to_string(),
                categories: vec!["imported".to_string()],
                ..CreateNoteInput::default()
            },
        )
        .unwrap();
        let stored = commands::get_note(&book, &id).unwrap();
        assert_eq!(stored.title, "From plugin");
        assert_eq!(stored.body, "Extracted text.");
        assert!(stored.categories.contains(&"imported".to_string()));
    }

    #[test]
    fn replace_body_overwrites_existing_note() {
        let (_dir, book) = book();
        let id = create_note(
            &book,
            &CreateNoteInput {
                title: "Note".to_string(),
                body: "before".to_string(),
                ..CreateNoteInput::default()
            },
        )
        .unwrap();
        replace_body(&book, &id, "after").unwrap();
        assert_eq!(commands::get_note(&book, &id).unwrap().body, "after");
    }

    #[test]
    fn replace_body_refuses_a_pin_locked_note_and_keeps_its_ciphertext() {
        let (_dir, book) = book();
        let key = crate::app::pinlock::set_book_pin(&book, "1234", None).unwrap();
        let id = create_note(
            &book,
            &CreateNoteInput {
                title: "Diary".to_string(),
                body: "secret".to_string(),
                ..CreateNoteInput::default()
            },
        )
        .unwrap();
        crate::app::pinlock::set_note_pin_locked(&book, &id, true, &key).unwrap();

        assert!(replace_body(&book, &id, "plugin plaintext").is_err());
        let stored = book
            .store
            .read_note(&crate::id::NoteId::parse(&id).unwrap())
            .unwrap();
        let decrypted = crate::pinlock::decrypt_note(&stored, &key).unwrap();
        assert_eq!(decrypted.body, "secret");
    }
}
