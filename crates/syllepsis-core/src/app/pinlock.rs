//! Application command surface for PIN-locked notes (privacy-security.md "PIN-Locked Notes").
//!
//! Like the rest of [`crate::app`], these are framework-agnostic functions over a [`Book`] the
//! Tauri shell wraps as commands (`commands::pinlock` there owns the *session* — which key, if
//! any, is currently held in memory — since that's process/UI state, not book state). Everything
//! here either manages the book-wide keycheck (`_pinlock.json`) or performs the lock/unlock
//! transition hygiene a single note's toggle requires: re-encrypt, seal or unseal its commentary
//! children, purge derived plaintext artifacts (embeddings, CRDT history), and let the existing
//! `is_searchable`/`is_publishable` predicates (already keyed on `Note::is_pin_locked`) take care
//! of the rest.

mod commentary_hygiene;
mod recovery;

use serde::{Deserialize, Serialize};

use crate::app::dto::NoteDto;
use crate::crdt::select_crdt_backend;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::pinlock::locked_objects::read_all_notes_refusing_load_issues;
use crate::pinlock::sidecar_hygiene::{
    purge_embedding_sidecar, reseed_crdt_sidecar, reseed_locked_crdt_sidecar,
};
use crate::pinlock::{self, BookKey};
use crate::storage::{Book, NoteStore};

pub use recovery::{decrypt_note_reporting_recovery, decrypt_note_with_recovery, DecryptedNote};

/// Outcome of [`set_note_pin_locked`]. Serializes as the note's [`NoteDto`] fields plus the extra
/// fields below, so a consumer that only expects a `NoteDto` keeps working.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PinLockTransitionResult {
    #[serde(flatten)]
    pub note: NoteDto,
    /// True when unlocking could not decrypt the stored body and restored it from an older
    /// plaintext copy (CRDT sidecar or a commentary merge base). That copy can predate the latest
    /// edits, so the user should be told to check the note.
    pub recovered_from_stale_base: bool,
    /// Commentary children sealed (on lock) or unsealed (on unlock) together with the note.
    pub commentary_objects_transitioned: usize,
}

/// Whether the book has a PIN configured (`_pinlock.json` present).
pub fn is_pin_configured(book: &Book) -> bool {
    pinlock::keycheck::is_configured(&book.root)
}

/// The book's keycheck hint (if a PIN is configured), for the "forgot your PIN?" prompt.
pub fn pin_hint(book: &Book) -> CoreResult<Option<String>> {
    match pinlock::load_pinlock(&book.root) {
        Ok(keycheck) => Ok(keycheck.hint),
        Err(CoreError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Set the book's PIN for the first time. Fails if one is already configured (use
/// [`change_book_pin`] to rotate it) or if the PIN is shorter than the configured minimum.
pub fn set_book_pin(book: &Book, pin: &str, hint: Option<String>) -> CoreResult<BookKey> {
    if is_pin_configured(book) {
        return Err(CoreError::PinLock(
            "book already has a PIN; use change_book_pin to change it".to_string(),
        ));
    }
    pinlock::create_pinlock(&book.root, pin, hint)
}

/// Verify `pin` against the book's keycheck, returning the derived key on success. If an earlier
/// PIN change was interrupted, it is finished first (either the old or the new PIN works) and the
/// key of the resulting keycheck is returned.
pub fn unlock_book(book: &Book, pin: &str) -> CoreResult<BookKey> {
    if let Some(current_key) =
        pinlock::resume_interrupted_rotation(book, pin, decrypt_note_with_recovery)?
    {
        return Ok(current_key);
    }
    pinlock::verify_pin(&book.root, pin)
}

/// Update the book's PIN hint without changing the PIN itself.
pub fn set_pin_hint(book: &Book, hint: Option<String>) -> CoreResult<()> {
    pinlock::keycheck::set_hint(&book.root, hint)
}

/// Change the book's PIN: verify the old one, mint a fresh keycheck (new salt/key), and
/// re-encrypt every locked note and sealed commentary under the new key. The caller (tauri
/// boundary) is responsible for dropping any remembered/vaulted key for this book afterward.
///
/// All-or-nothing: a failure anywhere leaves the book fully openable under `old_pin`, and an
/// interruption is finished on the next PIN entry. The mechanics live in [`pinlock::rotation`].
pub fn change_book_pin(
    book: &Book,
    old_pin: &str,
    new_pin: &str,
    hint: Option<String>,
) -> CoreResult<BookKey> {
    pinlock::rotation::rotate_book_pin(book, old_pin, new_pin, hint, decrypt_note_with_recovery)
}

/// Remove the book's PIN entirely: every locked note is unlocked (full unlock hygiene, including
/// its commentary), any remaining sealed commentary is unsealed, then the keycheck is deleted.
/// The caller must already hold a verified key (from [`unlock_book`]).
///
/// Refuses while any note file fails to load (it could be a locked note that would be orphaned
/// forever once the keycheck is gone) or while an interrupted PIN change is pending. Stops at the
/// first object that fails to decrypt and names it.
pub fn remove_book_pin(book: &Book, key: &BookKey) -> CoreResult<()> {
    if pinlock::has_interrupted_rotation(book) {
        return Err(CoreError::PinLock(
            "an interrupted PIN change must be finished first: unlock the book with its PIN"
                .to_string(),
        ));
    }
    ensure_key_matches_book_keycheck(book, key)?;
    for note in read_all_notes_refusing_load_issues(book)? {
        if note.is_pin_locked() {
            set_note_pin_locked(book, note.id.as_str(), false, key).map_err(|error| {
                CoreError::PinLock(format!(
                    "note {} (\"{}\") could not be unlocked: {error}",
                    note.id, note.title
                ))
            })?;
        }
    }
    commentary_hygiene::unseal_every_remaining_sealed_commentary(book, key)?;
    pinlock::remove_pinlock(&book.root)
}

/// Refuse a key that was not derived from this book's current keycheck. A session key carried
/// over from another book (or from before a PIN change) would otherwise stamp notes with a
/// `key_id` no PIN of this book can ever reproduce.
fn ensure_key_matches_book_keycheck(book: &Book, key: &BookKey) -> CoreResult<()> {
    let current = pinlock::load_pinlock(&book.root)?;
    if current.key_id != key.key_id() {
        return Err(CoreError::PinLock(
            "the unlocked key does not match this book's PIN; unlock this book again".to_string(),
        ));
    }
    Ok(())
}

/// Lock or unlock a single note. Requires a verified [`BookKey`] either way (unlocking needs it to
/// decrypt; locking needs it to match the book's configured PIN).
///
/// **Lock** hygiene (privacy-security.md): encrypt summary+body, seal every commentary child
/// (their bodies and merge bases are plaintext copies of this note), purge the embedding sidecar,
/// and destroy the plaintext CRDT history by reseeding a fresh LWW document from the ciphertext.
/// The note file is written *last*: it is the commit point, so a failure in any earlier step
/// leaves the note plaintext and the lock can simply be retried.
///
/// **Unlock**: decrypt (with stale-copy recovery, reported in the result), unseal commentary,
/// save plaintext, and reseed the sidecar with the book's configured backend. Everything that can
/// fail on decrypt happens before any write, and commentary is written before the note, so a
/// failed unlock is likewise retryable.
pub fn set_note_pin_locked(
    book: &Book,
    id: &str,
    locked: bool,
    key: &BookKey,
) -> CoreResult<PinLockTransitionResult> {
    let note_id = NoteId::parse(id)?;
    let mut note = book.store.read_note(&note_id)?;

    if locked {
        if note.is_pin_locked() {
            return Err(CoreError::PinLock("note is already locked".to_string()));
        }
        if !note.supports_pin_lock() {
            return Err(CoreError::PinLock(format!(
                "{} notes cannot be PIN-locked in phase 1",
                note.object_type
            )));
        }
        ensure_key_matches_book_keycheck(book, key)?;
        pinlock::encrypt_note(&mut note, key)?;
        let sealed_commentary = commentary_hygiene::seal_commentary_children(book, &note.id, key)?;
        purge_embedding_sidecar(book, &note.id)?;
        reseed_locked_crdt_sidecar(book, &note.id, &note.body)?;
        book.save_note(&note)?;
        // After the save (the commit point): a failed purge leaves a locked note whose stale rows
        // the next prune removes, never a plaintext note missing from the index.
        crate::app::search::purge_note_from_index(book, &note.id)?;
        Ok(PinLockTransitionResult {
            note: NoteDto::from_note(&note),
            recovered_from_stale_base: false,
            commentary_objects_transitioned: sealed_commentary,
        })
    } else {
        if !note.is_pin_locked() {
            return Err(CoreError::PinLock("note is not locked".to_string()));
        }
        let decrypted = decrypt_note_reporting_recovery(book, &note, key)?;
        let unsealed_commentary =
            commentary_hygiene::unseal_commentary_children_in_memory(book, &note.id, key)?;
        commentary_hygiene::write_unsealed_commentary(book, &unsealed_commentary)?;
        let plain = decrypted.note;
        book.save_note(&plain)?;
        let backend = select_crdt_backend(&book.config.sync);
        reseed_crdt_sidecar(book, &plain.id, &plain.body, backend.as_ref())?;
        Ok(PinLockTransitionResult {
            note: NoteDto::from_note(&plain),
            recovered_from_stale_base: decrypted.recovered_from_stale_base,
            commentary_objects_transitioned: unsealed_commentary.len(),
        })
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_asset_refs;
#[cfg(test)]
mod tests_commentary;
#[cfg(test)]
mod tests_lock_retry;
