//! Finishing a PIN rotation that was interrupted (crash, power loss) before it could complete or
//! roll back. Runs on the next PIN entry, since recovering the keys needs a PIN.
//!
//! Policy: if the rotation never took effect (the keycheck on disk is still the old one and no
//! object carries the new key id), the journal is simply discarded. Otherwise it is rolled
//! *forward* — the user chose the new PIN moments before the interruption, and finishing is the
//! only direction that never has to rewrite an object a second time. Either PIN works for this:
//! the journal recovers both keys from either one.

use super::keycheck::load_pinlock;
use super::locked_objects::{
    decrypt_locked_object, read_every_locked_object, save_object_encrypted_under_key,
    LockedNoteDecryptor,
};
use super::rotation_journal::PinRotationJournal;
use super::BookKey;
use crate::error::{CoreError, CoreResult};
use crate::storage::atomic::write_atomic;
use crate::storage::{layout, Book};

/// Whether a rotation journal is present (an interrupted PIN change awaits a PIN entry).
pub fn has_interrupted_rotation(book: &Book) -> bool {
    super::rotation_journal::rotation_journal_path(&book.root).is_file()
}

/// Resolve an interrupted rotation using `pin` (old or new). Returns `Ok(None)` when there is no
/// journal, otherwise the key of the keycheck now on disk. On a partial failure the journal is
/// kept, so the next attempt picks up where this one stopped.
pub fn resume_interrupted_rotation(
    book: &Book,
    pin: &str,
    decrypt_locked_note: LockedNoteDecryptor,
) -> CoreResult<Option<BookKey>> {
    let Some(journal) = PinRotationJournal::load(&book.root)? else {
        return Ok(None);
    };
    let keys = journal.unlock_both_keys(pin)?;
    let locked_objects = read_every_locked_object(book)?;

    let keycheck_on_disk_is_new = load_pinlock(&book.root)?.key_id == keys.new_key.key_id();
    let any_object_under_new_key = locked_objects
        .iter()
        .any(|object| object.key_id() == keys.new_key.key_id());
    if !keycheck_on_disk_is_new && !any_object_under_new_key {
        PinRotationJournal::remove(&book.root)?;
        return Ok(Some(keys.old_key));
    }

    write_atomic(
        &layout::pinlock_path(&book.root),
        journal.new_keycheck_bytes(),
    )?;
    let mut unconverted = Vec::new();
    for object in &locked_objects {
        // Only objects under the old key belong to this rotation. Anything under some third key
        // was unreadable before the rotation too; refusing over it would block every unlock.
        if object.key_id() != keys.old_key.key_id() {
            continue;
        }
        let converted = decrypt_locked_object(book, object, &keys.old_key, decrypt_locked_note)
            .and_then(|plaintext| {
                save_object_encrypted_under_key(book, object.kind, &plaintext, &keys.new_key)
            });
        if let Err(error) = converted {
            unconverted.push(format!("{}: {error}", object.describe()));
        }
    }
    if !unconverted.is_empty() {
        return Err(CoreError::PinLock(format!(
            "finishing an interrupted PIN change left {} object(s) unconverted: {}",
            unconverted.len(),
            unconverted.join("; ")
        )));
    }
    PinRotationJournal::remove(&book.root)?;
    Ok(Some(keys.new_key))
}
