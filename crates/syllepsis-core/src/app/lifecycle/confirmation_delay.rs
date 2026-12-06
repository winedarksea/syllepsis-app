//! The `privacy.confirmation_delay_hours` cooling-off period (design_details.md, "Locked files"):
//! removing a lifecycle lock, or permanently purging a lock-mode note from the trash, only takes
//! effect once this delay has passed, so a late-night session cannot strip protection and destroy
//! a note in one sitting.
//!
//! Removal is an explicit two-step: [`set_note_lock_at`] with [`LockMode::None`] records
//! `lifecycle.unlock_requested_at` and leaves `lifecycle.lock` untouched, so every guard that reads
//! the lock (`guard_locked_merge`, `update_note`'s proposal path, AI apply) keeps enforcing it.
//! A due request is applied only by an explicit pass ([`finalize_due_unlock_requests`], run by the
//! startup sweep) or by requesting removal again once due — never by a guard reading the clock, so
//! no code path can observe a half-applied unlock.

use chrono::{DateTime, Duration, Utc};

use crate::app::dto::NoteDto;
use crate::config::PrivacyConfig;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::metadata::{Lifecycle, LockMode};
use crate::model::Note;
use crate::storage::{Book, NoteStore};

/// The configured confirmation delay. `u32` hours always fits a [`Duration`]; the `Option` is kept
/// so callers treat an unrepresentable value as "never" rather than panicking.
fn confirmation_delay(privacy: &PrivacyConfig) -> Option<Duration> {
    Duration::try_hours(i64::from(privacy.confirmation_delay_hours))
}

/// When an action started at `started_at` clears the confirmation delay, or `None` if that instant
/// is past chrono's range (i.e. never).
pub fn confirmation_delay_elapses_at(
    started_at: DateTime<Utc>,
    privacy: &PrivacyConfig,
) -> Option<DateTime<Utc>> {
    started_at.checked_add_signed(confirmation_delay(privacy)?)
}

/// Whether an action started at `started_at` has cleared the confirmation delay as of `now`.
fn confirmation_delay_has_elapsed(
    started_at: DateTime<Utc>,
    privacy: &PrivacyConfig,
    now: DateTime<Utc>,
) -> bool {
    confirmation_delay_elapses_at(started_at, privacy).is_some_and(|due| now >= due)
}

/// When a pending lock removal takes effect, or `None` when there is no pending request (or it
/// can never take effect).
pub fn unlock_request_effective_at(
    lifecycle: &Lifecycle,
    privacy: &PrivacyConfig,
) -> Option<DateTime<Utc>> {
    if lifecycle.lock == LockMode::None {
        return None;
    }
    confirmation_delay_elapses_at(lifecycle.unlock_requested_at?, privacy)
}

fn unlock_request_is_due(
    lifecycle: &Lifecycle,
    privacy: &PrivacyConfig,
    now: DateTime<Utc>,
) -> bool {
    lifecycle.lock != LockMode::None
        && lifecycle
            .unlock_requested_at
            .is_some_and(|requested_at| confirmation_delay_has_elapsed(requested_at, privacy, now))
}

/// Whether a trashed note must stay in the trash because it is lock-mode and was trashed less than
/// the confirmation delay ago. Applies to every purge path, including "empty trash now".
pub(super) fn is_trashed_lock_note_awaiting_confirmation_delay(
    note: &Note,
    privacy: &PrivacyConfig,
    now: DateTime<Utc>,
) -> bool {
    let lifecycle = &note.metadata.lifecycle;
    lifecycle.lock != LockMode::None
        && lifecycle
            .marked_for_deletion_at
            .is_some_and(|trashed_at| !confirmation_delay_has_elapsed(trashed_at, privacy, now))
}

/// Apply a lock-mode change as of `now`. Setting a lock (either mode) takes effect at once and
/// clears any pending removal. Setting [`LockMode::None`] on a locked note records a removal
/// request instead (keeping the first request time on repeats) and only removes the lock when the
/// confirmation delay is zero or the existing request is already due.
pub(super) fn apply_lock_mode_change(
    lifecycle: &mut Lifecycle,
    requested_mode: LockMode,
    privacy: &PrivacyConfig,
    now: DateTime<Utc>,
) {
    if requested_mode != LockMode::None || lifecycle.lock == LockMode::None {
        lifecycle.lock = requested_mode;
        lifecycle.unlock_requested_at = None;
        return;
    }
    let requested_at = *lifecycle.unlock_requested_at.get_or_insert(now);
    if confirmation_delay_has_elapsed(requested_at, privacy, now) {
        lifecycle.lock = LockMode::None;
        lifecycle.unlock_requested_at = None;
    }
}

/// Set a note's lock mode as of `now` (see [`apply_lock_mode_change`] for the removal semantics).
pub fn set_note_lock_at(
    book: &Book,
    id: &str,
    mode: LockMode,
    now: DateTime<Utc>,
) -> CoreResult<NoteDto> {
    let privacy = book.config.privacy.clone();
    super::edit_note(book, id, |note| {
        apply_lock_mode_change(&mut note.metadata.lifecycle, mode, &privacy, now)
    })
}

/// Set a note's lock mode (`None`, `UnlockDelay`, or `FactCheckGate`). Removing a lock becomes a
/// pending request that takes effect after `privacy.confirmation_delay_hours`.
pub fn set_note_lock(book: &Book, id: &str, mode: LockMode) -> CoreResult<NoteDto> {
    set_note_lock_at(book, id, mode, Utc::now())
}

/// Withdraw a pending lock removal; the lock stays as it is.
pub fn cancel_unlock_request(book: &Book, id: &str) -> CoreResult<NoteDto> {
    super::edit_note(book, id, |note| {
        note.metadata.lifecycle.unlock_requested_at = None
    })
}

/// Remove the lock from every note whose removal request has cleared the confirmation delay as of
/// `now`. Returns the ids unlocked. Notes whose request is not yet due are left untouched.
pub fn finalize_due_unlock_requests(book: &Book, now: DateTime<Utc>) -> CoreResult<Vec<String>> {
    let privacy = &book.config.privacy;
    let mut unlocked = Vec::new();
    for mut note in book.store.read_all_notes()? {
        if !unlock_request_is_due(&note.metadata.lifecycle, privacy, now) {
            continue;
        }
        note.metadata.lifecycle.lock = LockMode::None;
        note.metadata.lifecycle.unlock_requested_at = None;
        note.metadata.dates.updated = now;
        book.save_note(&note)?;
        unlocked.push(note.id.to_string());
    }
    Ok(unlocked)
}

/// Read one note's pending removal time, for callers that only hold an id.
pub fn note_unlock_request_effective_at(
    book: &Book,
    id: &str,
) -> CoreResult<Option<DateTime<Utc>>> {
    let note = book.store.read_note(&NoteId::parse(id)?)?;
    Ok(unlock_request_effective_at(
        &note.metadata.lifecycle,
        &book.config.privacy,
    ))
}
