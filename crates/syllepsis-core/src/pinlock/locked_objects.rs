//! Enumerating and re-keying everything stored under the book key: PIN-locked notes and the
//! sealed commentary children of locked notes ([`super::commentary_seal`]).
//!
//! Book-wide key operations (rotation, crash resume, PIN removal) must see *every* object under
//! the key. A note file that fails to parse is skipped by `read_all_notes`, and once the key it
//! was written under is replaced it can never be opened again, so enumeration refuses outright
//! while the store reports any load issue.

use zeroize::Zeroize;

use super::commentary_seal::{seal_commentary_note, unseal_commentary_note};
use super::sidecar_hygiene::reseed_locked_crdt_sidecar;
use super::{encrypt_note, BookKey};
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::{Book, NoteStore};

/// How a locked note is turned back into plaintext. Injected (rather than called directly)
/// because the caller that owns recovery-from-plaintext-artifacts lives in the `app` layer above
/// this module; see `app::pinlock::decrypt_note_with_recovery`.
pub type LockedNoteDecryptor<'a> = &'a dyn Fn(&Book, &Note, &BookKey) -> CoreResult<Note>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LockedObjectKind {
    Note,
    Commentary,
}

/// One object stored under the book key, exactly as read from disk.
pub(crate) struct LockedObject {
    pub kind: LockedObjectKind,
    pub stored: Note,
}

impl LockedObject {
    pub(crate) fn key_id(&self) -> &str {
        self.stored
            .encryption
            .as_ref()
            .map(|meta| meta.key_id.as_str())
            .unwrap_or_default()
    }

    pub(crate) fn describe(&self) -> String {
        let kind = match self.kind {
            LockedObjectKind::Note => "note",
            LockedObjectKind::Commentary => "commentary",
        };
        format!("{kind} {} (\"{}\")", self.stored.id, self.stored.title)
    }
}

/// A decrypted note whose sensitive strings are wiped when it goes out of scope, so plaintext
/// held across a rotation (for rollback) does not linger in freed memory.
pub(crate) struct PlaintextWipedOnDrop(pub Note);

impl Drop for PlaintextWipedOnDrop {
    fn drop(&mut self) {
        self.0.summary.zeroize();
        self.0.body.zeroize();
        if let Some(metadata) = self.0.commentary.as_mut() {
            for field in [
                &mut metadata.base_body,
                &mut metadata.base_body_sha256,
                &mut metadata.base_crdt_snapshot_b64,
                &mut metadata.fact_checked_text_sha256,
            ] {
                if let Some(value) = field.as_mut() {
                    value.zeroize();
                }
            }
        }
    }
}

/// Every note in the book, after a fresh scan, or an error naming each file that failed to load.
pub(crate) fn read_all_notes_refusing_load_issues(book: &Book) -> CoreResult<Vec<Note>> {
    Ok(read_notes_and_commentary_refusing_load_issues(book)?.0)
}

/// Every note and commentary object after a fresh scan of both, or an error naming each file
/// (note or `_commentary/`) that failed to load. Both reads happen before the issue check because
/// each scan refreshes its own part of `load_issues()`.
pub(crate) fn read_notes_and_commentary_refusing_load_issues(
    book: &Book,
) -> CoreResult<(Vec<Note>, Vec<Note>)> {
    book.store.refresh()?;
    let notes = book.store.read_all_notes()?;
    let commentary = book.read_all_commentary_notes()?;
    // Worlds hold no notes or keys, so a broken world file must not block a PIN operation.
    let issues = book.store.load_issues_excluding_worlds();
    if !issues.is_empty() {
        let files = issues
            .iter()
            .map(|issue| format!("{} ({})", issue.path, issue.error))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(CoreError::PinLock(format!(
            "refusing a book-wide PIN operation while note files fail to load, because a locked \
             note among them would be left under a key that no longer exists. Fix or remove: {files}"
        )));
    }
    Ok((notes, commentary))
}

/// Every PIN-locked note and sealed commentary object. Refuses on any note or commentary load
/// issue (a skipped sealed commentary would be orphaned just like a skipped locked note).
pub(crate) fn read_every_locked_object(book: &Book) -> CoreResult<Vec<LockedObject>> {
    let (notes, commentary) = read_notes_and_commentary_refusing_load_issues(book)?;
    let notes = notes
        .into_iter()
        .filter(Note::is_pin_locked)
        .map(|stored| LockedObject {
            kind: LockedObjectKind::Note,
            stored,
        });
    let commentary = commentary
        .into_iter()
        .filter(Note::is_pin_locked)
        .map(|stored| LockedObject {
            kind: LockedObjectKind::Commentary,
            stored,
        });
    Ok(notes.chain(commentary).collect())
}

/// Decrypt a locked object to plaintext under `key`.
pub(crate) fn decrypt_locked_object(
    book: &Book,
    object: &LockedObject,
    key: &BookKey,
    decrypt_locked_note: LockedNoteDecryptor,
) -> CoreResult<PlaintextWipedOnDrop> {
    let plain = match object.kind {
        LockedObjectKind::Note => decrypt_locked_note(book, &object.stored, key)?,
        LockedObjectKind::Commentary => unseal_commentary_note(&object.stored, key)?,
    };
    Ok(PlaintextWipedOnDrop(plain))
}

/// Encrypt `plaintext` under `key`, persist it, and reseed its CRDT sidecar from the new
/// ciphertext so no sidecar keeps ciphertext under a superseded key.
pub(crate) fn save_object_encrypted_under_key(
    book: &Book,
    kind: LockedObjectKind,
    plaintext: &PlaintextWipedOnDrop,
    key: &BookKey,
) -> CoreResult<()> {
    let mut sealed = plaintext.0.clone();
    sealed.encryption = None;
    match kind {
        LockedObjectKind::Note => {
            encrypt_note(&mut sealed, key)?;
            book.save_note(&sealed)?;
        }
        LockedObjectKind::Commentary => {
            seal_commentary_note(&mut sealed, key)?;
            book.save_commentary_note(&sealed)?;
        }
    }
    reseed_locked_crdt_sidecar(book, &sealed.id, &sealed.body)
}
