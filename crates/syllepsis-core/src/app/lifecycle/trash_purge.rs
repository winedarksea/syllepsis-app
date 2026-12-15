//! Permanent removal of trashed and vanishing notes: the scheduled sweep ([`purge_expired`]) and
//! "empty trash now" ([`purge_all_trash`]). Lock-mode notes trashed within
//! `privacy.confirmation_delay_hours` are kept back on every path.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use super::confirmation_delay::is_trashed_lock_note_awaiting_confirmation_delay;
use super::finalize_due_unlock_requests;
use crate::app::merge_redirects::write_purged_merge_redirect;
use crate::app::open_questions::delete_open_questions_about_purged_note;
use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::model::{Note, PriorEdge, PriorRef};
use crate::pinlock::sidecar_hygiene::purge_duplicate_dismissals;
use crate::sort;
use crate::storage::{Book, NoteStore};

/// What a trash purge did. Lock-mode notes trashed less than `privacy.confirmation_delay_hours`
/// ago are reported as skipped (not errors) and stay in the trash for a later run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TrashPurgeOutcome {
    pub purged: Vec<String>,
    pub skipped_awaiting_confirmation_delay: Vec<String>,
    /// Notes whose pending lock removal became due and was applied by the scheduled sweep.
    pub unlocked: Vec<String>,
    /// Set when `cleanup.deletion_delay_days` failed validation (e.g. a hand-edited 0): the
    /// delay-based purge of the Trash and the sync trash was refused, and this is the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletion_delay_rejected: Option<String>,
    /// Note files the purge could not parse, so it neither purged them nor re-pointed notes
    /// following them. Logged too; the UI can surface it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unreadable_note_file_count: usize,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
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
    outcome.deletion_delay_rejected = deletion_delay_refusal(book);
    if let Some(refusal) = &outcome.deletion_delay_rejected {
        tracing::warn!("trash purge kept every trashed note: {refusal}");
    }
    // Files a sync pass moved aside for a remote deletion share the same retention window; a
    // refused delay means "never purge", same as for notes.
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
///
/// Before anything is deleted, every kept note that follows a purged note is saved with the prior
/// the render bridging already gave it ([`persist_bridged_priors_over_purged_notes`]), and a
/// merged note's `merged_into` pointer is written to `_redirects/` before its file goes.
fn purge_notes_where(
    book: &Book,
    now: DateTime<Utc>,
    is_due: impl Fn(&Note) -> bool,
) -> CoreResult<TrashPurgeOutcome> {
    let privacy = &book.config.privacy;
    let mut outcome = TrashPurgeOutcome::default();
    let (due, mut kept): (Vec<Note>, Vec<Note>) = book
        .store
        .read_all_notes()?
        .into_iter()
        .partition(|note| is_due(note));
    // Read right after the scan above, which refreshed it. An unparseable file is skipped by that
    // scan: it may be a due note (left for a later run) or a successor of one (left unmoved).
    outcome.unreadable_note_file_count = book.store.unreadable_note_file_count();
    if outcome.unreadable_note_file_count > 0 {
        tracing::warn!(
            "trash purge skipped {} unreadable note file(s); any due among them stay, and any \
             following a purged note keep their old prior",
            outcome.unreadable_note_file_count
        );
    }
    let (kept_back, purgeable): (Vec<Note>, Vec<Note>) = due
        .into_iter()
        .partition(|note| is_trashed_lock_note_awaiting_confirmation_delay(note, privacy, now));
    outcome.skipped_awaiting_confirmation_delay =
        kept_back.iter().map(|note| note.id.to_string()).collect();
    kept.extend(kept_back);
    persist_bridged_priors_over_purged_notes(book, &kept, &purgeable, now)?;
    // Only needed to record whether a merged note was private; skip the category scan otherwise.
    let category_privacy = if purgeable
        .iter()
        .any(|note| note.metadata.lifecycle.merged_into.is_some())
    {
        Some(category_privacy_flags(book)?)
    } else {
        None
    };
    for note in purgeable {
        if let Some(category_privacy) = &category_privacy {
            write_purged_merge_redirect(book, &note, category_privacy, now)?;
        }
        // Before the delete: a failure leaves the note in the trash for the next run instead of
        // aborting the purge after a note is already gone.
        purge_duplicate_dismissals(book, &note.id)?;
        delete_open_questions_about_purged_note(book, &note, category_privacy.as_ref())?;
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

/// Save each kept note whose prior is a note about to be purged with that note's nearest kept
/// predecessor (the rule the render bridging applies in memory), so it keeps its place once the
/// predecessor's file is gone instead of dangling as a branch at the end of the book. A chain that
/// ends unsorted or loops is left as it is, as the render bridging leaves it. Any failed save
/// aborts the purge before a single note is deleted.
fn persist_bridged_priors_over_purged_notes(
    book: &Book,
    kept: &[Note],
    purged: &[Note],
    now: DateTime<Utc>,
) -> CoreResult<()> {
    let purged_by_ulid: HashMap<&str, &Note> = purged.iter().map(|n| (n.id.ulid(), n)).collect();
    for note in kept {
        let Some(PriorEdge {
            target: PriorRef::Note(parent),
            kind,
        }) = &note.prior
        else {
            continue;
        };
        if !purged_by_ulid.contains_key(parent.ulid()) {
            continue;
        }
        let Some(bridged_target) = sort::bridged_prior_for_removed(parent, &purged_by_ulid) else {
            continue;
        };
        if matches!(&bridged_target, PriorRef::Note(id) if id.same_identity(&note.id)) {
            continue; // the note itself closes the loop; leave it to the render bridging
        }
        let mut bridged = note.clone();
        bridged.prior = Some(PriorEdge {
            target: bridged_target,
            kind: *kind,
        });
        bridged.metadata.dates.updated = now;
        book.save_note(&bridged)?;
    }
    Ok(())
}

/// The configured deletion delay, or `None` ("never purge") when it fails validation.
/// `_config.yaml` is loaded unvalidated, so a hand-edited 0 would otherwise purge the whole Trash
/// on the next open, and a huge value would overflow chrono's date range.
pub(super) fn deletion_delay(book: &Book) -> Option<Duration> {
    if deletion_delay_refusal(book).is_some() {
        return None;
    }
    Duration::try_days(i64::from(book.config.cleanup.deletion_delay_days))
}

/// Why the configured deletion delay is refused, or `None` when it is within the accepted range.
fn deletion_delay_refusal(book: &Book) -> Option<String> {
    book.config
        .cleanup
        .validate_deletion_delay_days()
        .err()
        .map(|error| format!("{error}; the delay-based purge is skipped until it is fixed"))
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

#[cfg(test)]
#[path = "trash_purge_tests.rs"]
mod tests;
