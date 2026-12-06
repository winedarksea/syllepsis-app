//! Permanent removal of trashed and vanishing notes: the scheduled sweep ([`purge_expired`]) and
//! "empty trash now" ([`purge_all_trash`]). Lock-mode notes trashed within
//! `privacy.confirmation_delay_hours` are kept back on every path.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use super::confirmation_delay::is_trashed_lock_note_awaiting_confirmation_delay;
use super::finalize_due_unlock_requests;
use crate::error::CoreResult;
use crate::model::Note;
use crate::storage::{Book, NoteStore};

/// What a trash purge did. Lock-mode notes trashed less than `privacy.confirmation_delay_hours`
/// ago are reported as skipped (not errors) and stay in the trash for a later run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashPurgeOutcome {
    pub purged: Vec<String>,
    pub skipped_awaiting_confirmation_delay: Vec<String>,
    /// Notes whose pending lock removal became due and was applied by the scheduled sweep.
    pub unlocked: Vec<String>,
}

/// The scheduled lifecycle sweep as of `now`, run on startup (and on demand): applies lock
/// removals whose confirmation delay has passed, then permanently removes every note whose
/// deletion delay has elapsed or whose `vanish_at` has passed. Driven by `now` rather than
/// [`Utc::now`] so it is testable.
///
/// Inline images are left to [`crate::app::image_assets::delete_orphaned_assets`]: forks and
/// merges share asset files, and only that sweep checks every other note's references.
pub fn purge_expired(book: &Book, now: DateTime<Utc>) -> CoreResult<TrashPurgeOutcome> {
    let unlocked = finalize_due_unlock_requests(book, now)?;
    let delay = deletion_delay(book);
    let mut outcome = purge_notes_where(book, now, |note| is_due_for_purge(note, delay, now))?;
    outcome.unlocked = unlocked;
    // Files a sync pass moved aside for a remote deletion share the same retention window; an
    // unrepresentable delay means "never purge", same as for notes.
    if let Some(retention) = delay {
        crate::sync::purge_expired_sync_trash(&book.root, retention, now)?;
    }
    Ok(outcome)
}

/// [`purge_expired`] as of the current wall clock — the entry point the shell calls on startup or
/// from a "sweep now" action.
pub fn purge_expired_now(book: &Book) -> CoreResult<TrashPurgeOutcome> {
    purge_expired(book, Utc::now())
}

/// Permanently remove every note that is marked for deletion, regardless of whether the
/// deletion delay has elapsed. Used when the user explicitly requests immediate purge
/// ("empty trash now"); lock-mode notes still wait out the confirmation delay.
pub fn purge_all_trash(book: &Book) -> CoreResult<TrashPurgeOutcome> {
    purge_all_trash_at(book, Utc::now())
}

/// [`purge_all_trash`] as of `now` (testable clock).
pub fn purge_all_trash_at(book: &Book, now: DateTime<Utc>) -> CoreResult<TrashPurgeOutcome> {
    purge_notes_where(book, now, |note| {
        note.metadata.lifecycle.marked_for_deletion_at.is_some()
    })
}

/// Delete every note (then every commentary note) matching `is_due`, except lock-mode notes still
/// inside the confirmation delay, whose commentary is kept with them. Each note is deleted before
/// its commentary, so a failure part-way leaves extra content behind for the next run rather than
/// a surviving note that has lost its commentary.
fn purge_notes_where(
    book: &Book,
    now: DateTime<Utc>,
    is_due: impl Fn(&Note) -> bool,
) -> CoreResult<TrashPurgeOutcome> {
    let privacy = &book.config.privacy;
    let mut outcome = TrashPurgeOutcome::default();
    for note in book.store.read_all_notes()? {
        if !is_due(&note) {
            continue;
        }
        if is_trashed_lock_note_awaiting_confirmation_delay(&note, privacy, now) {
            outcome
                .skipped_awaiting_confirmation_delay
                .push(note.id.to_string());
            continue;
        }
        book.delete_note(&note.id)?;
        outcome.purged.push(note.id.to_string());
        crate::app::commentary::delete_parent_commentary_now(book, note.id.as_str())?;
    }
    // Read after the parent pass, so commentary it already removed is not listed again.
    for note in book.read_all_commentary_notes()? {
        let parent_is_kept_back = note.commentary.as_ref().is_some_and(|commentary| {
            outcome
                .skipped_awaiting_confirmation_delay
                .contains(&commentary.parent_note_id.to_string())
        });
        if parent_is_kept_back || !is_due(&note) {
            continue;
        }
        if is_trashed_lock_note_awaiting_confirmation_delay(&note, privacy, now) {
            outcome
                .skipped_awaiting_confirmation_delay
                .push(note.id.to_string());
            continue;
        }
        book.delete_commentary_note(&note.id)?;
        outcome.purged.push(note.id.to_string());
    }
    if !outcome.purged.is_empty() {
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(outcome)
}

/// The configured deletion delay, or `None` when it is too large to represent: such a delay means
/// "never purge" rather than a panic in the startup purge.
pub(super) fn deletion_delay(book: &Book) -> Option<Duration> {
    Duration::try_days(i64::from(book.config.cleanup.deletion_delay_days))
}

/// When a note marked at `marked_at` becomes due, or `None` if that instant is unrepresentable
/// (i.e. never).
pub(super) fn purge_due_at(
    marked_at: DateTime<Utc>,
    delay: Option<Duration>,
) -> Option<DateTime<Utc>> {
    marked_at.checked_add_signed(delay?)
}

/// Whether a note has passed either expiry clock: the deletion-delay window after a
/// `marked_for_deletion_at`, or its self-destruct `vanish_at`.
fn is_due_for_purge(note: &Note, delay: Option<Duration>, now: DateTime<Utc>) -> bool {
    let deletion_due = note
        .metadata
        .lifecycle
        .marked_for_deletion_at
        .and_then(|marked| purge_due_at(marked, delay))
        .is_some_and(|due| now >= due);
    let vanish_due = note
        .metadata
        .lifecycle
        .vanish_at
        .is_some_and(|vanish| now >= vanish);
    deletion_due || vanish_due
}
