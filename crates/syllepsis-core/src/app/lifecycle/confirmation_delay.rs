//! The `privacy.confirmation_delay_hours` cooling-off period (design_details.md, "Locked files"):
//! lowering a lifecycle lock (fact-check gate to unlock delay, or any lock to none), or permanently
//! purging a lock-mode note from the trash, only takes effect once this delay has passed, so a
//! late-night session cannot strip protection and destroy a note in one sitting.
//!
//! A downgrade is an explicit two-step: [`set_note_lock_at`] with a weaker mode records
//! `lifecycle.unlock_requested_at` and `unlock_request_target` and leaves `lifecycle.lock`
//! untouched, so every guard that reads the lock (`guard_locked_merge`, `update_note`'s proposal
//! path, AI apply) keeps enforcing it. A due request is applied only by an explicit pass
//! ([`finalize_due_unlock_requests`], run by the startup sweep) or by requesting the same downgrade
//! again once due — never by a guard reading the clock, so no code path can observe a half-applied
//! downgrade. Strengthening (none to any lock, unlock delay to fact-check gate) applies at once.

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

/// When a pending lock downgrade takes effect, or `None` when there is no pending request (or it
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

/// Make `mode` the lock as of `now` and drop any pending downgrade. `lock_set_at` moves only when
/// the mode actually changes, so re-selecting the current lock cannot restart (or shorten) the
/// unlock delay of proposals already waiting on it.
pub(crate) fn put_lock_in_force(lifecycle: &mut Lifecycle, mode: LockMode, now: DateTime<Utc>) {
    if lifecycle.lock != mode || (mode != LockMode::None && lifecycle.lock_set_at.is_none()) {
        lifecycle.lock_set_at = (mode != LockMode::None).then_some(now);
    }
    lifecycle.lock = mode;
    clear_pending_downgrade(lifecycle);
}

fn clear_pending_downgrade(lifecycle: &mut Lifecycle) {
    lifecycle.unlock_requested_at = None;
    lifecycle.unlock_request_target = LockMode::None;
}

/// Apply a lock-mode change as of `now`. A change that keeps or raises protection takes effect at
/// once and clears any pending downgrade. A change that lowers it records a pending request
/// instead, and only applies when the confirmation delay is zero or the request is already due.
/// Repeating a request keeps its first time; asking for a deeper downgrade than the pending one
/// restarts the clock, since it removes protection the earlier request left in place.
pub(super) fn apply_lock_mode_change(
    lifecycle: &mut Lifecycle,
    requested_mode: LockMode,
    privacy: &PrivacyConfig,
    now: DateTime<Utc>,
) {
    if requested_mode.protection_rank() >= lifecycle.lock.protection_rank() {
        put_lock_in_force(lifecycle, requested_mode, now);
        return;
    }
    let keeps_pending_time = lifecycle.unlock_requested_at.is_some()
        && requested_mode.protection_rank() >= lifecycle.unlock_request_target.protection_rank();
    let requested_at = match lifecycle.unlock_requested_at {
        Some(requested_at) if keeps_pending_time => requested_at,
        _ => now,
    };
    lifecycle.unlock_requested_at = Some(requested_at);
    lifecycle.unlock_request_target = requested_mode;
    if confirmation_delay_has_elapsed(requested_at, privacy, now) {
        put_lock_in_force(lifecycle, requested_mode, now);
    }
}

/// Set a note's lock mode as of `now` (see [`apply_lock_mode_change`] for the downgrade semantics).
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

/// Set a note's lock mode (`None`, `UnlockDelay`, or `FactCheckGate`). Lowering protection becomes
/// a pending request that takes effect after `privacy.confirmation_delay_hours`.
pub fn set_note_lock(book: &Book, id: &str, mode: LockMode) -> CoreResult<NoteDto> {
    set_note_lock_at(book, id, mode, Utc::now())
}

/// Withdraw a pending lock downgrade; the lock stays as it is.
pub fn cancel_unlock_request(book: &Book, id: &str) -> CoreResult<NoteDto> {
    super::edit_note(book, id, |note| {
        clear_pending_downgrade(&mut note.metadata.lifecycle)
    })
}

/// Apply every pending downgrade that has cleared the confirmation delay as of `now`. Returns the
/// ids changed. Notes whose request is not yet due are left untouched.
pub fn finalize_due_unlock_requests(book: &Book, now: DateTime<Utc>) -> CoreResult<Vec<String>> {
    let privacy = &book.config.privacy;
    let mut unlocked = Vec::new();
    for mut note in book.store.read_all_notes()? {
        if !unlock_request_is_due(&note.metadata.lifecycle, privacy, now) {
            continue;
        }
        let target = note.metadata.lifecycle.unlock_request_target;
        put_lock_in_force(&mut note.metadata.lifecycle, target, now);
        note.metadata.dates.updated = now;
        book.save_note(&note)?;
        unlocked.push(note.id.to_string());
    }
    Ok(unlocked)
}

/// Read one note's pending downgrade time, for callers that only hold an id.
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
