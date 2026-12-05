//! Crash-safe PIN rotation: swap a book's keycheck and re-encrypt every object under the book key
//! (locked notes and sealed commentary) under the new key, or leave the book exactly as it was.
//!
//! Rotation is the one PIN operation that can lose notes, because it touches the keycheck *and*
//! every locked object's ciphertext. Three failure windows are closed explicitly:
//!
//! 1. **Zero-keycheck window** — the keycheck is overwritten through `write_atomic` (temp file +
//!    rename), so `_pinlock.json` always names either the old keycheck or the new one.
//! 2. **Mixed-key window on failure** — every locked object is decrypted up front (aborting before
//!    any write if one can't be read, or if any note file fails to load at all) and the plaintext
//!    is held in memory, so a later failure is rolled back: old keycheck bytes restored, converted
//!    objects re-encrypted under the old key. Rollback continues past a failed write and names
//!    every object it could not restore.
//! 3. **Mixed-key window on interruption** — a crash cannot run the rollback, so a journal
//!    ([`super::rotation_journal`]) is written before the first change and removed after the last;
//!    the next PIN entry resumes it ([`super::rotation_resume`]).
//!
//! Every rewritten object also gets a freshly reseeded LWW sidecar, so no CRDT history keeps
//! ciphertext under a superseded key.

use super::keycheck::{mint_keycheck, write_keycheck};
pub use super::locked_objects::LockedNoteDecryptor;
use super::locked_objects::{
    decrypt_locked_object, read_every_locked_object, save_object_encrypted_under_key, LockedObject,
    PlaintextWipedOnDrop,
};
use super::rotation_journal::PinRotationJournal;
use super::BookKey;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::atomic::write_atomic;
use crate::storage::{layout, Book};

/// A locked object's pre-flight state: as stored under the old key, plus its plaintext. The
/// plaintext is what makes rollback possible at all — once an object has been rewritten under
/// the new key its old ciphertext is gone from disk.
struct LockedObjectRotationPlan {
    object: LockedObject,
    plaintext: PlaintextWipedOnDrop,
}

/// Verify `old_pin`, mint a keycheck for `new_pin`, and re-encrypt every locked object under the
/// new key — atomically, in the sense that a failure anywhere leaves the book fully usable under
/// `old_pin`. Returns the new book key.
pub fn rotate_book_pin(
    book: &Book,
    old_pin: &str,
    new_pin: &str,
    hint: Option<String>,
    decrypt_locked_note: LockedNoteDecryptor,
) -> CoreResult<BookKey> {
    rotate_book_pin_observing_each_reencrypt(
        book,
        old_pin,
        new_pin,
        hint,
        decrypt_locked_note,
        &|_| Ok(()),
    )
}

/// [`rotate_book_pin`] with a seam for tests: `observe_before_note_reencrypt` runs immediately
/// before each object is rewritten under the new key, and an `Err` from it is treated exactly like
/// a re-encryption failure (a panic from it simulates a crash). That makes the rollback and resume
/// paths reachable without corrupting a real note or filling a real disk.
pub(crate) fn rotate_book_pin_observing_each_reencrypt(
    book: &Book,
    old_pin: &str,
    new_pin: &str,
    hint: Option<String>,
    decrypt_locked_note: LockedNoteDecryptor,
    observe_before_note_reencrypt: &dyn Fn(&Note) -> CoreResult<()>,
) -> CoreResult<BookKey> {
    // Finish an earlier interrupted rotation first; it would otherwise leave objects under a key
    // this rotation does not know about.
    super::rotation_resume::resume_interrupted_rotation(book, old_pin, decrypt_locked_note)?;
    let old_key = super::verify_pin(&book.root, old_pin)?;
    // Snapshot before anything is touched: these bytes are the only way back to the old PIN.
    let old_keycheck_json = std::fs::read_to_string(layout::pinlock_path(&book.root))?;

    let rotation_plans =
        build_rotation_plan_for_every_locked_object(book, &old_key, decrypt_locked_note)?;

    let (new_keycheck, new_key) = mint_keycheck(new_pin, hint)?;
    let journal = PinRotationJournal::new(old_keycheck_json, &old_key, &new_keycheck, &new_key)?;
    journal.write(&book.root)?;
    // Overwrite rather than remove-then-create, so the keycheck path is never absent. On failure
    // nothing was converted; a journal left behind is discarded by the next resume.
    write_keycheck(&book.root, &new_keycheck)?;

    for (plan_index, plan) in rotation_plans.iter().enumerate() {
        let reencrypt_result = observe_before_note_reencrypt(&plan.object.stored).and_then(|()| {
            save_object_encrypted_under_key(book, plan.object.kind, &plan.plaintext, &new_key)
        });
        if let Err(failure) = reencrypt_result {
            // Include the failing object: its save may have landed before a later step failed.
            let rollback = roll_back_partial_rotation(
                book,
                &journal,
                &rotation_plans[..=plan_index],
                &old_key,
            );
            return Err(describe_rotation_failure(&plan.object, failure, rollback));
        }
    }

    // A journal that fails to delete here is harmless: resume finds nothing left under the old
    // key and deletes it. Reporting the rotation as failed would be the wrong message.
    let _ = PinRotationJournal::remove(&book.root);
    Ok(new_key)
}

/// Pre-flight: decrypt-verify every locked object under the old key *before* any write happens.
fn build_rotation_plan_for_every_locked_object(
    book: &Book,
    old_key: &BookKey,
    decrypt_locked_note: LockedNoteDecryptor,
) -> CoreResult<Vec<LockedObjectRotationPlan>> {
    let mut rotation_plans = Vec::new();
    for object in read_every_locked_object(book)? {
        let plaintext = decrypt_locked_object(book, &object, old_key, decrypt_locked_note)
            .map_err(|error| {
                CoreError::PinLock(format!(
                    "{} could not be decrypted while changing the PIN: {error}",
                    object.describe()
                ))
            })?;
        rotation_plans.push(LockedObjectRotationPlan { object, plaintext });
    }
    Ok(rotation_plans)
}

/// Undo a rotation that failed partway through. Keycheck first: even if an object write then
/// fails, the book is at least openable under the old PIN, which is what the user will try. Every
/// object is attempted even after one fails, and each failure is reported. The journal is removed
/// only on a complete rollback; otherwise it stays so the next PIN entry can finish the job.
fn roll_back_partial_rotation(
    book: &Book,
    journal: &PinRotationJournal,
    possibly_converted: &[LockedObjectRotationPlan],
    old_key: &BookKey,
) -> CoreResult<()> {
    write_atomic(
        &layout::pinlock_path(&book.root),
        journal.old_keycheck_bytes(),
    )?;
    let unrestored = possibly_converted
        .iter()
        .filter_map(|plan| {
            save_object_encrypted_under_key(book, plan.object.kind, &plan.plaintext, old_key)
                .err()
                .map(|error| format!("{}: {error}", plan.object.describe()))
        })
        .collect::<Vec<_>>();
    if !unrestored.is_empty() {
        return Err(CoreError::PinLock(format!(
            "could not restore {} object(s) under the old PIN: {}. Unlocking the book with either \
             PIN will finish the interrupted change.",
            unrestored.len(),
            unrestored.join("; ")
        )));
    }
    PinRotationJournal::remove(&book.root)
}

/// Name the object that broke the rotation and say plainly whether the book is back on the old
/// PIN, because that determines what the user should do next (retry vs. restore a backup).
fn describe_rotation_failure(
    object: &LockedObject,
    failure: CoreError,
    rollback: CoreResult<()>,
) -> CoreError {
    match rollback {
        Ok(()) => CoreError::PinLock(format!(
            "PIN change aborted while re-encrypting {}: {failure}. \
             The book was rolled back and still opens with the old PIN.",
            object.describe()
        )),
        Err(rollback_error) => CoreError::PinLock(format!(
            "PIN change failed while re-encrypting {}: {failure}. \
             Rolling back to the old PIN also failed: {rollback_error}",
            object.describe()
        )),
    }
}

#[cfg(test)]
#[path = "tests_rotation.rs"]
mod tests;
