//! Commentary writes for a PIN-locked parent (decision 6): AI results, "previous version"
//! archives and applies on a note the user unlocked with the PIN session key.
//!
//! Every such write holds plaintext of the locked note, so it is sealed under the session key
//! before it reaches disk: a new commentary is built in memory, sealed, then saved once, and a
//! changed parent is re-encrypted with `pinlock::encrypt_for_save`. Nothing here writes plaintext.

use crate::app::commands::save_reconcile::refresh_pin_locked_sidecar;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::pinlock::{
    decrypt_note, encrypt_for_save, reseal_legacy_summary_hash, seal_commentary_note,
    unseal_commentary_note, BookKey,
};
use crate::storage::Book;

/// Save a freshly built commentary, sealed first when `seal_key` is given (its parent is
/// PIN-locked). Returns the note as written.
pub(crate) fn save_new_commentary_sealed_when(
    book: &Book,
    mut commentary: Note,
    seal_key: Option<&BookKey>,
) -> CoreResult<Note> {
    if let Some(key) = seal_key {
        seal_commentary_note(&mut commentary, key)?;
    }
    book.save_commentary_note(&commentary)?;
    Ok(commentary)
}

/// The parent as plaintext plus the key its derived writes must be sealed with: `Some` exactly when
/// the stored parent is PIN-locked. A locked parent with no session key is refused with
/// `locked_message`.
pub(crate) fn readable_parent<'key>(
    stored_parent: &Note,
    pin_key: Option<&'key BookKey>,
    locked_message: impl FnOnce() -> String,
) -> CoreResult<(Note, Option<&'key BookKey>)> {
    if !stored_parent.is_pin_locked() {
        return Ok((stored_parent.clone(), None));
    }
    let key = pin_key.ok_or_else(|| CoreError::Locked(locked_message()))?;
    Ok((decrypt_note(stored_parent, key)?, Some(key)))
}

/// Persist `plain_parent`'s changes over the stored ciphertext note: the content fields are
/// re-encrypted (unchanged fields keep their stored bytes) and every other field is taken from
/// `plain_parent`. The whole-body LWW sidecar follows the new ciphertext, as on an editor save.
pub(crate) fn save_pin_locked_parent(
    book: &Book,
    stored_parent: &Note,
    plain_parent: &Note,
    key: &BookKey,
) -> CoreResult<Note> {
    let mut ciphertext_parent = plain_parent.clone();
    ciphertext_parent.summary = stored_parent.summary.clone();
    ciphertext_parent.body = stored_parent.body.clone();
    ciphertext_parent.encryption = stored_parent.encryption.clone();
    ciphertext_parent.metadata.locked_asset_refs = stored_parent.metadata.locked_asset_refs.clone();
    encrypt_for_save(
        &mut ciphertext_parent,
        &plain_parent.summary,
        &plain_parent.body,
        key,
    )?;
    refresh_pin_locked_sidecar(book, &ciphertext_parent)?;
    book.save_note(&ciphertext_parent)?;
    Ok(ciphertext_parent)
}

/// Open a sealed commentary for listing when the key is at hand. One that stays sealed (no key, or
/// a key that does not open it) is blanked like `NoteDto::from_note` blanks a locked note. With
/// the key, a summary hash an older build left in clear is sealed and saved on the way.
pub(crate) fn readable_for_listing(
    book: &Book,
    mut note: Note,
    pin_key: Option<&BookKey>,
) -> CoreResult<(Note, bool)> {
    if !note.is_pin_locked() {
        return Ok((note, false));
    }
    if let Some(key) = pin_key {
        if reseal_legacy_summary_hash(&mut note, key)? {
            book.save_commentary_note(&note)?;
        }
        match unseal_commentary_note(&note, key) {
            Ok(unsealed) => return Ok((unsealed, false)),
            Err(error) => {
                tracing::warn!(commentary = %crate::log_redaction::loggable(&note.id), error = %crate::log_redaction::loggable(&error), "sealed commentary did not open")
            }
        }
    }
    let mut blanked = note;
    blanked.summary.clear();
    blanked.body.clear();
    if let Some(metadata) = blanked.commentary.as_mut() {
        metadata.base_body = None;
        metadata.base_body_sha256 = None;
        metadata.base_summary_sha256 = None;
        metadata.base_crdt_snapshot_b64 = None;
        metadata.fact_checked_text_sha256 = None;
    }
    Ok((blanked, true))
}
