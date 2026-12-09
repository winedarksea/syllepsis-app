//! Sealing and unsealing the commentary children of a note as it is PIN-locked or unlocked.
//!
//! Why seal rather than delete: proposals, "previous version" footnotes and user comments are
//! commentary the user may have written or still want, and deleting user-authored content is not
//! an acceptable price for privacy. Sealing encrypts every plaintext copy (body, merge-base body,
//! its hash, and the base CRDT snapshot) under the same book key, and unlock reverses it exactly.
//! See `pinlock::commentary_seal` for the field format.

use crate::crdt::select_crdt_backend;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::Note;
use crate::pinlock::sidecar_hygiene::{
    purge_embedding_sidecar, reseed_crdt_sidecar, reseed_locked_crdt_sidecar,
};
use crate::pinlock::{seal_commentary_note, unseal_commentary_note, BookKey};
use crate::storage::Book;

fn commentary_children_of(book: &Book, parent_id: &NoteId) -> CoreResult<Vec<Note>> {
    Ok(book
        .read_all_commentary_notes()?
        .into_iter()
        .filter(|commentary| {
            commentary
                .commentary
                .as_ref()
                .is_some_and(|metadata| metadata.parent_note_id.same_identity(parent_id))
        })
        .collect())
}

/// Seal every plaintext commentary child of a note being locked; returns how many were sealed.
///
/// Per child, derived copies go first (embedding purge, sidecar reseed from the sealed body) and
/// the sealed file is written last, so a failure leaves that child plaintext and a retry redoes
/// it completely. Children already sealed under `key` (an interrupted earlier attempt) are
/// skipped; one sealed under any other key means the book's keys are inconsistent, and locking
/// stops rather than guess.
pub(super) fn seal_commentary_children(
    book: &Book,
    parent_id: &NoteId,
    key: &BookKey,
) -> CoreResult<usize> {
    let mut sealed_count = 0;
    for mut commentary in commentary_children_of(book, parent_id)? {
        if let Some(existing) = commentary.encryption.as_ref() {
            if existing.key_id == key.key_id() {
                continue;
            }
            return Err(CoreError::PinLock(format!(
                "commentary {} is sealed under a different key; refusing to lock its parent",
                commentary.id
            )));
        }
        seal_commentary_note(&mut commentary, key)?;
        purge_embedding_sidecar(book, &commentary.id)?;
        reseed_locked_crdt_sidecar(book, &commentary.id, &commentary.body)?;
        book.save_commentary_note(&commentary)?;
        sealed_count += 1;
    }
    Ok(sealed_count)
}

/// One sealed commentary child of a note being unlocked: the stored sealed copy (kept so a failed
/// unlock can put it back) and its plaintext.
pub(super) struct CommentaryUnsealPlan {
    pub(super) sealed_original: Note,
    pub(super) unsealed: Note,
}

/// Plaintext copies of every sealed commentary child, computed before anything is written so a
/// decrypt failure aborts the unlock with nothing changed.
pub(super) fn unseal_commentary_children_in_memory(
    book: &Book,
    parent_id: &NoteId,
    key: &BookKey,
) -> CoreResult<Vec<CommentaryUnsealPlan>> {
    commentary_children_of(book, parent_id)?
        .into_iter()
        .filter(|commentary| commentary.is_pin_locked())
        .map(|commentary| {
            let unsealed = unseal_commentary_note(&commentary, key).map_err(|error| {
                CoreError::PinLock(format!(
                    "commentary {} could not be unsealed: {error}",
                    commentary.id
                ))
            })?;
            Ok(CommentaryUnsealPlan {
                sealed_original: commentary,
                unsealed,
            })
        })
        .collect()
}

/// Undo [`write_unsealed_commentary`] after a failed unlock: write every sealed original back and
/// reseed its sidecar from the ciphertext, so no plaintext copy of a still-locked note survives.
/// Keeps going past a failed child (each restored child is one fewer plaintext copy) and returns
/// the first failure.
pub(super) fn restore_sealed_commentary(
    book: &Book,
    plans: &[CommentaryUnsealPlan],
) -> CoreResult<()> {
    let mut first_failure = None;
    for plan in plans {
        let sealed = &plan.sealed_original;
        let restored = book
            .save_commentary_note(sealed)
            .and_then(|()| reseed_locked_crdt_sidecar(book, &sealed.id, &sealed.body));
        if let Err(error) = restored {
            tracing::error!(commentary = %crate::log_redaction::loggable(&sealed.id), error = %crate::log_redaction::loggable(&error), "re-sealing commentary failed");
            first_failure.get_or_insert(error);
        }
    }
    first_failure.map_or(Ok(()), Err)
}

/// Persist unsealed commentary and give each a sidecar under the book's configured backend.
pub(super) fn write_unsealed_commentary(book: &Book, unsealed: &[Note]) -> CoreResult<()> {
    let backend = select_crdt_backend(&book.config.sync);
    for commentary in unsealed {
        book.save_commentary_note(commentary)?;
        reseed_crdt_sidecar(book, &commentary.id, &commentary.body, backend.as_ref())?;
    }
    Ok(())
}

/// PIN removal: unseal any sealed commentary left after every locked note was unlocked (e.g. its
/// parent was deleted while locked). Without this it would be unreadable once the keycheck goes.
pub(super) fn unseal_every_remaining_sealed_commentary(
    book: &Book,
    key: &BookKey,
) -> CoreResult<()> {
    let mut unsealed = Vec::new();
    for commentary in book.read_all_commentary_notes()? {
        if commentary.is_pin_locked() {
            unsealed.push(unseal_commentary_note(&commentary, key).map_err(|error| {
                CoreError::PinLock(format!(
                    "commentary {} (\"{}\") could not be unsealed: {error}",
                    commentary.id, commentary.title
                ))
            })?);
        }
    }
    write_unsealed_commentary(book, &unsealed)
}
