//! Body-protection checks shared by merge, split and extract. Each rewrites a note's body outside
//! `update_note`, so it applies the same policies itself: PIN-locked notes are refused (their
//! stored body is ciphertext), and a lifecycle lock (`UnlockDelay` / `FactCheckGate`) is enforced
//! through [`evaluate_merge_gate`].

use chrono::Utc;

use crate::app::lifecycle::{evaluate_merge_gate, MergeGate};
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::storage::Book;

/// Refuse a merge or split touching a PIN-locked note. `book.store.read_note` returns the raw
/// stored `Note`, which for a locked note means base64 ciphertext in `summary`/`body`; splicing or
/// slicing that as plaintext would corrupt it, and the AEAD tag then fails on the next unlock.
pub(super) fn refuse_pin_locked_body_rewrite(note: &Note, refusal: &str) -> CoreResult<()> {
    if note.is_pin_locked() {
        return Err(CoreError::PinLock(refusal.to_string()));
    }
    Ok(())
}

/// Refuse a body rewrite of a lifecycle-locked note. A merge/split is a direct edit made now with
/// no fact-check attached, so an `UnlockDelay` note refuses (unless the delay is zero) and a
/// `FactCheckGate` note always refuses; the user unlocks or edits through a proposal instead.
///
/// The unlock-delay refusal names no retry time: the delay counts from a proposal, and a direct
/// edit has none, so any "after <time>" would move forward on every attempt and never arrive.
pub(super) fn refuse_body_rewrite_of_lifecycle_locked_note(
    book: &Book,
    note: &Note,
) -> CoreResult<()> {
    let now = Utc::now();
    match evaluate_merge_gate(
        note.metadata.lifecycle.lock,
        now,
        false,
        &book.config.privacy,
        now,
    ) {
        MergeGate::Allowed => Ok(()),
        MergeGate::WaitUntil(_) => Err(CoreError::Locked(format!(
            "'{}' is locked with an unlock delay, so it cannot be merged or split directly; \
             remove the lock, or edit it through a proposal",
            note.title
        ))),
        MergeGate::NeedsFactCheck => Err(CoreError::Locked(format!(
            "'{}' requires a passing fact-check before its body can be rewritten",
            note.title
        ))),
    }
}

/// Same rule as `note_save`: a pack note whose body changed must not be overwritten by a later
/// pack re-import.
pub(super) fn mark_pack_note_locally_modified_if_body_changed(note: &mut Note, stored_body: &str) {
    if !note.metadata.packs.packs.is_empty() && note.body != stored_body {
        note.metadata.packs.locally_modified = true;
    }
}
