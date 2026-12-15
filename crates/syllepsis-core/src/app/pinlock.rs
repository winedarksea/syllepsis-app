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
use crate::app::open_questions::{
    delete_open_questions_before_pin_lock, refuse_pin_lock_with_uncheckable_questions,
    restore_deleted_open_questions,
};
use crate::crdt::select_crdt_backend;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::pinlock::locked_objects::read_all_notes_refusing_load_issues;
use crate::pinlock::sidecar_hygiene::{
    purge_duplicate_dismissals, purge_embedding_sidecar, reseed_crdt_sidecar,
    reseed_locked_crdt_sidecar,
};
use crate::pinlock::{self, BookKey};
use crate::storage::{Book, NoteStore};

pub use recovery::{decrypt_note_reporting_recovery, decrypt_note_with_recovery, DecryptedNote};

/// Outcome of [`change_book_pin`]: the new key, plus the locked notes whose body ciphertext was
/// unreadable and was re-encrypted from an older plaintext copy (see
/// [`DecryptedNote::recovered_from_stale_base`]). The user should be told to check those notes.
#[derive(Debug)]
pub struct PinChangeOutcome {
    pub new_key: BookKey,
    pub notes_recovered_from_stale_base: Vec<String>,
}

/// Outcome of [`unlock_book_reporting_recovery`]: the verified key, plus the locked notes a
/// resumed (interrupted) PIN change re-encrypted from an older plaintext copy. Empty unless an
/// interrupted rotation was finished and hit a damaged note.
#[derive(Debug)]
pub struct PinUnlockOutcome {
    pub key: BookKey,
    pub notes_recovered_from_stale_base: Vec<String>,
}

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
    unlock_book_reporting_recovery(book, pin).map(|outcome| outcome.key)
}

/// [`unlock_book`], also reporting notes that finishing an interrupted PIN change restored from a
/// stale copy. The user-facing unlock uses this so such notes are never re-encrypted silently.
pub fn unlock_book_reporting_recovery(book: &Book, pin: &str) -> CoreResult<PinUnlockOutcome> {
    let recovered_note_ids = std::cell::RefCell::new(std::collections::BTreeSet::new());
    let decrypt_and_record_recovery = |book: &Book, note: &crate::model::Note, key: &BookKey| {
        decrypt_recording_stale_recovery(book, note, key, &recovered_note_ids)
    };
    if let Some(current_key) =
        pinlock::resume_interrupted_rotation(book, pin, &decrypt_and_record_recovery)?
    {
        return Ok(PinUnlockOutcome {
            key: current_key,
            notes_recovered_from_stale_base: recovered_note_ids.into_inner().into_iter().collect(),
        });
    }
    Ok(PinUnlockOutcome {
        key: pinlock::verify_pin(&book.root, pin)?,
        notes_recovered_from_stale_base: Vec::new(),
    })
}

/// Decrypts `note`, adding its id to `recovered_note_ids` when the body came from a stale copy.
fn decrypt_recording_stale_recovery(
    book: &Book,
    note: &crate::model::Note,
    key: &BookKey,
    recovered_note_ids: &std::cell::RefCell<std::collections::BTreeSet<String>>,
) -> CoreResult<crate::model::Note> {
    let decrypted = decrypt_note_reporting_recovery(book, note, key)?;
    if decrypted.recovered_from_stale_base {
        recovered_note_ids
            .borrow_mut()
            .insert(note.id.as_str().to_string());
    }
    Ok(decrypted.note)
}

/// Change the book's PIN: verify the old one, mint a fresh keycheck (new salt/key), and
/// re-encrypt every locked note and sealed commentary under the new key. The caller (tauri
/// boundary) is responsible for dropping any remembered/vaulted key for this book afterward.
///
/// All-or-nothing: a failure anywhere leaves the book fully openable under `old_pin`, and an
/// interruption is finished on the next PIN entry. The mechanics live in [`pinlock::rotation`].
/// A note restored from a stale copy on the way is reported, never silently re-encrypted.
pub fn change_book_pin(
    book: &Book,
    old_pin: &str,
    new_pin: &str,
    hint: Option<String>,
) -> CoreResult<PinChangeOutcome> {
    let recovered_note_ids = std::cell::RefCell::new(std::collections::BTreeSet::new());
    let decrypt_and_record_recovery = |book: &Book, note: &crate::model::Note, key: &BookKey| {
        decrypt_recording_stale_recovery(book, note, key, &recovered_note_ids)
    };
    let new_key = pinlock::rotation::rotate_book_pin(
        book,
        old_pin,
        new_pin,
        hint,
        &decrypt_and_record_recovery,
    )?;
    Ok(PinChangeOutcome {
        new_key,
        notes_recovered_from_stale_base: recovered_note_ids.into_inner().into_iter().collect(),
    })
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
/// delete the open questions about it, scrub the note's snapshots from the synced pack manifests,
/// and destroy the plaintext CRDT history by reseeding a fresh LWW document from the ciphertext.
/// The note file is written *last*: it is the commit point, so a failure in any earlier step
/// leaves the note plaintext and the lock can simply be retried.
///
/// **Unlock**: decrypt (with stale-copy recovery, reported in the result), unseal commentary,
/// reseed the sidecar with the book's configured backend, then save plaintext. Everything that can
/// fail on decrypt happens before any write, and the note file is again written last. If any write
/// fails, the commentary and sidecar already made plaintext are sealed again (the note is still
/// locked on disk, so plaintext copies of it must not stay behind), and the unlock is retryable.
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
        refuse_pin_lock_with_uncheckable_questions(book, &note.id)?;
        pinlock::encrypt_note(&mut note, key)?;
        let sealed_commentary = commentary_hygiene::seal_commentary_children(book, &note.id, key)?;
        purge_embedding_sidecar(book, &note.id)?;
        // Before the commit point: losing a dismissal only brings the pair back to the queue,
        // while a kept one would go on (synced) relating the sealed note to another.
        purge_duplicate_dismissals(book, &note.id)?;
        // `_packs/` syncs: its baseline snapshots of this note are plaintext copies of the body.
        crate::app::pack_manifest_privacy::scrub_pack_history_for_pin_lock(&book.root, &note.id)?;
        reseed_locked_crdt_sidecar(book, &note.id, &note.body)?;
        // Plaintext that may quote this note, and synced. Deleted last before the commit point and
        // put back if it fails: unlike the purges above, this is the user's own text.
        let deleted_questions = delete_open_questions_before_pin_lock(book, &note.id)?;
        if let Err(save_error) = book.save_note(&note) {
            restore_deleted_open_questions(deleted_questions);
            return Err(save_error);
        }
        // After the save (the commit point): a failed purge leaves a locked note whose stale rows
        // the next prune removes, never a plaintext note missing from the index.
        crate::app::search::purge_note_from_index(book, &note.id)?;
        // Purge again: a queued embedding job may have written a sidecar between the first purge
        // and the save, while its post-write recheck still saw the note unlocked. Any write after
        // the save is caught by that recheck.
        purge_embedding_sidecar(book, &note.id)?;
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
        let unseal_plans =
            commentary_hygiene::unseal_commentary_children_in_memory(book, &note.id, key)?;
        let plain = decrypted.note;
        if let Err(failure) = write_unlocked_note_and_commentary(book, &plain, &unseal_plans) {
            return Err(roll_back_failed_unlock(book, &note, &unseal_plans, failure));
        }
        Ok(PinLockTransitionResult {
            note: NoteDto::from_note(&plain),
            recovered_from_stale_base: decrypted.recovered_from_stale_base,
            commentary_objects_transitioned: unseal_plans.len(),
        })
    }
}

/// The unlock's writes, note file last (the commit point).
fn write_unlocked_note_and_commentary(
    book: &Book,
    plain: &crate::model::Note,
    unseal_plans: &[commentary_hygiene::CommentaryUnsealPlan],
) -> CoreResult<()> {
    let unsealed: Vec<crate::model::Note> = unseal_plans
        .iter()
        .map(|plan| plan.unsealed.clone())
        .collect();
    commentary_hygiene::write_unsealed_commentary(book, &unsealed)?;
    let backend = select_crdt_backend(&book.config.sync);
    reseed_crdt_sidecar(book, &plain.id, &plain.body, backend.as_ref())?;
    book.save_note(plain)
}

/// After a failed unlock write: seal the commentary again and put the note's ciphertext sidecar
/// back, then return the original failure (plus the rollback's, if that also failed).
fn roll_back_failed_unlock(
    book: &Book,
    locked_note: &crate::model::Note,
    unseal_plans: &[commentary_hygiene::CommentaryUnsealPlan],
    failure: CoreError,
) -> CoreError {
    let commentary_rollback = commentary_hygiene::restore_sealed_commentary(book, unseal_plans);
    let sidecar_rollback = reseed_locked_crdt_sidecar(book, &locked_note.id, &locked_note.body);
    match commentary_rollback.and(sidecar_rollback) {
        Ok(()) => failure,
        Err(rollback_failure) => CoreError::PinLock(format!(
            "unlocking failed ({failure}), and sealing its commentary and sidecar again also \
             failed ({rollback_failure}); unlock the note again to finish"
        )),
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
#[cfg(test)]
mod tests_stale_recovery_report;
#[cfg(all(test, feature = "loro"))]
mod tests_unlock_loro_history;
#[cfg(all(test, unix))]
mod tests_unlock_rollback;
