//! Decrypting a locked note, with a narrow recovery path for body ciphertext that an older,
//! broken lock transition (or a text merge over ciphertext) already corrupted.

use crate::crdt::{select_crdt_backend, CrdtBackend, LwwBackend};
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::pinlock::{self, BookKey};
use crate::storage::{layout, Book};

/// A decrypted note plus whether its body came from a recovery copy rather than its ciphertext.
#[derive(Debug, Clone)]
pub struct DecryptedNote {
    pub note: Note,
    /// The body was restored from an older plaintext copy (CRDT sidecar or commentary merge
    /// base), which can predate the last edits. Callers that persist the result must say so.
    pub recovered_from_stale_base: bool,
}

/// Strict decrypt first; if the body ciphertext fails AEAD/base64, recover the body from a
/// plaintext CRDT sidecar or a commentary merge base when one still exists. The PIN/key must still
/// decrypt the summary, so recovery never applies to a wrong key.
pub fn decrypt_note_reporting_recovery(
    book: &Book,
    note: &Note,
    key: &BookKey,
) -> CoreResult<DecryptedNote> {
    match pinlock::decrypt_note(note, key) {
        Ok(plain) => Ok(DecryptedNote {
            note: plain,
            recovered_from_stale_base: false,
        }),
        Err(decrypt_error) => {
            let recovered_body = recover_body_from_plaintext_artifacts(book, note, key).map_err(
                |recovery_error| {
                    CoreError::PinLock(format!(
                        "{decrypt_error}; plaintext recovery failed: {recovery_error}"
                    ))
                },
            )?;
            Ok(DecryptedNote {
                note: pinlock::decrypt_note_with_recovered_body(note, key, recovered_body)?,
                recovered_from_stale_base: true,
            })
        }
    }
}

/// [`decrypt_note_reporting_recovery`] without the report, for read paths and rotation (which
/// re-encrypts whatever it decrypted) that have no channel to surface it.
pub fn decrypt_note_with_recovery(book: &Book, note: &Note, key: &BookKey) -> CoreResult<Note> {
    decrypt_note_reporting_recovery(book, note, key).map(|decrypted| decrypted.note)
}

fn recover_body_from_plaintext_artifacts(
    book: &Book,
    note: &Note,
    key: &BookKey,
) -> CoreResult<String> {
    if let Ok(body) = recover_body_from_crdt_sidecar(book, note) {
        return Ok(body);
    }
    recover_body_from_commentary_base_body(book, note, key)
}

fn recover_body_from_crdt_sidecar(book: &Book, note: &Note) -> CoreResult<String> {
    let path = layout::crdt_sidecar_path(&book.root, &note.id);
    let bytes = std::fs::read(&path)?;
    let actor = crate::sync::actor_id_for(&book.root)?;
    let configured = select_crdt_backend(&book.config.sync);
    if let Ok(doc) = configured.load_document(&actor, &bytes) {
        let text = doc.text();
        if usable_recovered_body(&text, note) {
            return Ok(text);
        }
    }
    let lww = LwwBackend;
    if configured.name() != lww.name() {
        if let Ok(doc) = lww.load_document(&actor, &bytes) {
            let text = doc.text();
            if usable_recovered_body(&text, note) {
                return Ok(text);
            }
        }
    }
    Err(CoreError::PinLock(
        "no usable plaintext body was found in the CRDT sidecar".to_string(),
    ))
}

/// Merge bases of the note's commentary children. Sealed children (the normal state for a locked
/// note's commentary) are unsealed in memory with the same key.
fn recover_body_from_commentary_base_body(
    book: &Book,
    note: &Note,
    key: &BookKey,
) -> CoreResult<String> {
    for commentary in book.read_all_commentary_notes()? {
        let is_child = commentary
            .commentary
            .as_ref()
            .is_some_and(|metadata| metadata.parent_note_id.same_identity(&note.id));
        if !is_child {
            continue;
        }
        let readable = if commentary.is_pin_locked() {
            match pinlock::unseal_commentary_note(&commentary, key) {
                Ok(unsealed) => unsealed,
                Err(_) => continue,
            }
        } else {
            commentary
        };
        let base_body = readable
            .commentary
            .as_ref()
            .and_then(|metadata| metadata.base_body.as_ref());
        if let Some(base_body) = base_body {
            if usable_recovered_body(base_body, note) {
                return Ok(base_body.clone());
            }
        }
    }
    Err(CoreError::PinLock(
        "no usable plaintext body was found in commentary base bodies".to_string(),
    ))
}

/// A recovery copy is usable only if it is non-empty and is not just the (corrupted) ciphertext.
fn usable_recovered_body(text: &str, note: &Note) -> bool {
    !text.is_empty() && text != note.body
}
