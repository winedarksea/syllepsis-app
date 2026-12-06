//! Stale-save detection for PIN-locked notes.
//!
//! An unlocked PIN-locked note's stored body is ciphertext, so `update_note` cannot run the CRDT
//! stale-save merge on it and core has no key to compare plaintext. The caller holding the session
//! key (the tauri boundary) runs this check before re-encrypting the editor's text.

use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::pinlock::{decrypt_note, BookKey};

/// Refuse an editor save of a PIN-locked note whose editor loaded an older body than the one now
/// stored (another window or a sync saved since), unless the editor text already equals the stored
/// body. Without this the stale text silently replaces the newer body: locked notes are whole-body
/// last-write-wins. `baseline_body` is the plaintext the editor loaded; `None` is not checked, and
/// neither is a note that is not PIN-locked (`update_note` merges those itself).
pub fn refuse_stale_pin_locked_editor_save(
    stored: &Note,
    editor_body: &str,
    baseline_body: Option<&str>,
    key: &BookKey,
) -> CoreResult<()> {
    let Some(baseline_body) = baseline_body else {
        return Ok(());
    };
    if !stored.is_pin_locked() {
        return Ok(());
    }
    let stored_plaintext_body = decrypt_note(stored, key)?.body;
    if stored_plaintext_body == baseline_body || stored_plaintext_body == editor_body {
        return Ok(());
    }
    Err(CoreError::InvalidBook(format!(
        "'{}' was changed elsewhere after this editor loaded it; reload the note before saving so \
         the newer text is not overwritten",
        stored.title
    )))
}
