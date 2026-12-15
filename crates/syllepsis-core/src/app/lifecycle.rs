//! Application command surface for the **privacy & lifecycle** policy (privacy-security.md):
//! marking content private/archived/locked, the delayed-deletion ("mark for deletion") flow with
//! its scheduled purge, vanishing notes, and the centralized policy overview that backs the
//! settings panel.
//!
//! The on-disk fields these act on ([`Lifecycle`](crate::model::metadata::Lifecycle),
//! [`LockMode`], and the per-category capability flags) shipped in Phase 1; this is the behavior
//! layer that finally reads them. Privacy is three independent capabilities (hidden /
//! exclude-from-search / exclude-from-publish) with `private` retained as a preset that sets all
//! three. Categories split `hidden` in two: the category-only `hidden` and `hide_tagged_notes`
//! (see [`category_flags`]). Like the rest of [`crate::app`], every function is a framework-agnostic operation over a
//! [`Book`] the Tauri shell wraps as a command.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::LockMode;
use crate::model::{Note, ObjectType};
use crate::storage::{Book, NoteStore};

mod category_flags;
mod confirmation_delay;
mod deletion_records;
mod image_object_deletion;
mod trash_purge;
pub use category_flags::{
    category_hidden_note_count, category_tagged_note_count, set_category_exclude_from_publish,
    set_category_exclude_from_search, set_category_hidden, set_category_hide_tagged_notes,
    set_category_private,
};
pub(crate) use confirmation_delay::put_lock_in_force;
pub use confirmation_delay::{
    cancel_unlock_request, confirmation_delay_elapses_at, finalize_due_unlock_requests,
    note_unlock_request_effective_at, set_note_lock, set_note_lock_at, unlock_request_effective_at,
};
pub(crate) use deletion_records::{
    category_privacy_for_deletion, settle_records_before_note_deletion,
};
pub use image_object_deletion::delete_image_object_now;
use trash_purge::{deletion_delay, purge_due_at};
pub use trash_purge::{
    purge_all_trash, purge_all_trash_at, purge_expired, purge_expired_now, TrashPurgeOutcome,
};

/// One note awaiting permanent removal, with the moment its delay elapses so the UI can show a
/// countdown ("purges in 3 days") and offer restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PendingDeletion {
    pub id: String,
    pub title: String,
    pub marked_at: DateTime<Utc>,
    pub purge_at: DateTime<Utc>,
}

/// A lightweight note reference for the policy lists (id + title only; the panel links out to the
/// full note).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteRef {
    pub id: String,
    pub title: String,
}

impl NoteRef {
    fn of(note: &Note) -> NoteRef {
        NoteRef {
            id: note.id.to_string(),
            title: note.title.clone(),
        }
    }
}

/// A locked note plus its lock mode, for the policy panel's "locked" section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct LockedNote {
    pub id: String,
    pub title: String,
    pub mode: LockMode,
    /// When a pending lock removal takes effect (`None` when none is pending or it never can).
    pub unlock_effective_at: Option<DateTime<Utc>>,
    /// The mode the pending request lowers the lock to. Read it only alongside
    /// `unlock_effective_at`: `LockMode::None` means the pending request removes the lock, while
    /// any other value is a weaker lock the note keeps after the delay.
    pub unlock_target: LockMode,
}

/// The single "what is restricted in this book" snapshot the centralized policy view renders
/// (privacy-security.md "Centralized Policy View").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PolicyOverview {
    /// Notes hidden from the main UI / default views / exports.
    pub hidden_notes: Vec<NoteRef>,
    /// Notes excluded from search + RAG retrieval.
    pub search_excluded_notes: Vec<NoteRef>,
    /// Notes excluded from the git publish + static-site publish.
    pub publish_excluded_notes: Vec<NoteRef>,
    pub archived_notes: Vec<NoteRef>,
    pub locked_notes: Vec<LockedNote>,
    /// Notes PIN-locked (`Note::is_pin_locked`) — distinct from `locked_notes` above, which is the
    /// unrelated unlock-delay/fact-check-gate `LockMode` feature.
    pub pin_locked_notes: Vec<NoteRef>,
    pub pending_deletion: Vec<PendingDeletion>,
    /// Categories hidden themselves (sidebar, facets); their notes stay visible.
    pub hidden_categories: Vec<String>,
    /// Categories whose tagged notes are hidden from default views (`hide_tagged_notes`).
    pub notes_hidden_categories: Vec<String>,
    /// Categories whose notes are excluded from search + RAG.
    pub search_excluded_categories: Vec<String>,
    /// Categories (and their notes) excluded from the publish.
    pub publish_excluded_categories: Vec<String>,
    pub unlock_delay_hours: u32,
    pub confirmation_delay_hours: u32,
}

/// Load a note, apply `mutate`, stamp `updated`, persist, and return the API shape. The shared
/// spine of every single-note lifecycle toggle below.
fn edit_note(book: &Book, id: &str, mutate: impl FnOnce(&mut Note)) -> CoreResult<NoteDto> {
    let mut note = book.store.read_note(&NoteId::parse(id)?)?;
    mutate(&mut note);
    note.metadata.dates.updated = Utc::now();
    book.save_note(&note)?;
    Ok(NoteDto::from_note(&note))
}

/// Toggle a note's `private` **preset**: a convenience that turns on (or off) all three independent
/// capabilities at once — hidden from default views, excluded from search/RAG, and excluded from the
/// git publish (see [`crate::app::publish`]). Use the granular setters below to control each
/// capability independently.
pub fn set_note_private(book: &Book, id: &str, private: bool) -> CoreResult<NoteDto> {
    let updated = edit_note(book, id, |note| {
        note.metadata.lifecycle.hidden = private;
        note.metadata.lifecycle.exclude_from_search = private;
        note.metadata.lifecycle.exclude_from_publish = private;
    })?;
    if private {
        purge_search_index_row(book, id)?;
    }
    Ok(updated)
}

/// Toggle a note's `hidden` flag (kept out of the main UI / default views / exports).
pub fn set_note_hidden(book: &Book, id: &str, hidden: bool) -> CoreResult<NoteDto> {
    edit_note(book, id, |note| note.metadata.lifecycle.hidden = hidden)
}

/// Toggle a note's `exclude_from_search` flag (kept out of search + RAG retrieval).
pub fn set_note_exclude_from_search(book: &Book, id: &str, exclude: bool) -> CoreResult<NoteDto> {
    let updated = edit_note(book, id, |note| {
        note.metadata.lifecycle.exclude_from_search = exclude
    })?;
    if exclude {
        purge_search_index_row(book, id)?;
    }
    Ok(updated)
}

/// Excluding a note must remove its plaintext from `search.sqlite` now, not at the next search.
fn purge_search_index_row(book: &Book, id: &str) -> CoreResult<()> {
    crate::app::search::purge_note_from_index(book, &NoteId::parse(id)?)
}

/// Toggle a note's `exclude_from_publish` flag (gitignored + withheld from the static-site publish).
pub fn set_note_exclude_from_publish(book: &Book, id: &str, exclude: bool) -> CoreResult<NoteDto> {
    edit_note(book, id, |note| {
        note.metadata.lifecycle.exclude_from_publish = exclude
    })
}

/// Toggle a note's `archived` flag (hidden from default views but kept and reversible).
pub fn set_note_archived(book: &Book, id: &str, archived: bool) -> CoreResult<NoteDto> {
    let note = book.store.read_note(&NoteId::parse(id)?)?;
    if archived && matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing) {
        return Err(CoreError::InvalidBook(
            "pictures and drawings cannot be archived; delete them instead".to_string(),
        ));
    }
    edit_note(book, id, |note| note.metadata.lifecycle.archived = archived)
}

/// Toggle "Keep as reference" ([`crate::model::Lifecycle::reference_only`]): the note leaves the
/// Notebox's To place scope and badge but stays searchable and in every other list.
///
/// Already at the requested value: nothing is written, so a stale row or repeated click does not
/// rewrite the file or bump `updated` (which would churn sync and git).
pub fn set_note_reference_only(book: &Book, id: &str, reference_only: bool) -> CoreResult<NoteDto> {
    let stored = book.store.read_note(&NoteId::parse(id)?)?;
    if stored.metadata.lifecycle.reference_only == reference_only {
        return Ok(NoteDto::from_note(&stored));
    }
    edit_note(book, id, |note| {
        note.metadata.lifecycle.reference_only = reference_only
    })
}

/// "Mark for deletion": start the deletion-delay window rather than removing the note now
/// (privacy-security.md "Deletion Delay"). The note stays on disk but drops out of default views
/// until [`purge_expired`] removes it once the configured delay elapses; [`restore_note`] cancels.
pub fn request_deletion(book: &Book, id: &str) -> CoreResult<NoteDto> {
    let note = book.store.read_note(&NoteId::parse(id)?)?;
    if matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing) {
        return Err(CoreError::InvalidBook(
            "pictures and drawings are deleted immediately after confirmation".to_string(),
        ));
    }
    let updated = edit_note(book, id, |note| {
        note.metadata.lifecycle.marked_for_deletion_at = Some(Utc::now())
    })?;
    crate::app::commentary::mark_parent_commentary_for_deletion(book, id)?;
    Ok(updated)
}

/// A restored note, plus a notice when restoring did not put it back where it was. Serialized
/// flat (the note's fields and `restore_notice`), so a client reading it as a plain note still
/// works.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct RestoredNote {
    #[serde(flatten)]
    pub note: NoteDto,
    pub restore_notice: Option<String>,
}

/// Cancel a pending deletion, returning the note to active use.
///
/// A merged source stops redirecting to its merge target: it is a live note of its own again.
/// It is **not** re-placed: the merge moved its successors to follow its predecessor (or the
/// target), and they stay there, so the restored note becomes a second child of its old prior and
/// renders as a branch until the user places it. Its text is also still inside the merge target.
/// [`RestoredNote::restore_notice`] says so, for the UI to show.
pub fn restore_note(book: &Book, id: &str) -> CoreResult<RestoredNote> {
    let mut was_merged_into = None;
    let updated = edit_note(book, id, |note| {
        was_merged_into = note.metadata.lifecycle.merged_into.take();
        note.metadata.lifecycle.marked_for_deletion_at = None;
    })?;
    crate::app::commentary::restore_parent_commentary_from_deletion(book, id)?;
    let restore_notice = was_merged_into.map(|_| {
        "Restored, but not re-placed: the notes that followed it were moved when it was merged, \
         and its text is still in the note it was merged into."
            .to_string()
    });
    Ok(RestoredNote {
        note: updated,
        restore_notice,
    })
}

/// Aggregate every restriction in the book into one [`PolicyOverview`] for the settings panel.
pub fn policy_overview(book: &Book) -> CoreResult<PolicyOverview> {
    let delay = deletion_delay(book);
    let mut overview = PolicyOverview {
        hidden_notes: Vec::new(),
        search_excluded_notes: Vec::new(),
        publish_excluded_notes: Vec::new(),
        archived_notes: Vec::new(),
        locked_notes: Vec::new(),
        pin_locked_notes: Vec::new(),
        pending_deletion: Vec::new(),
        hidden_categories: Vec::new(),
        notes_hidden_categories: Vec::new(),
        search_excluded_categories: Vec::new(),
        publish_excluded_categories: Vec::new(),
        unlock_delay_hours: book.config.privacy.unlock_delay_hours,
        confirmation_delay_hours: book.config.privacy.confirmation_delay_hours,
    };

    for note in book
        .store
        .read_all_notes()?
        .into_iter()
        .chain(book.read_all_commentary_notes()?.into_iter())
    {
        let life = &note.metadata.lifecycle;
        if life.hidden {
            overview.hidden_notes.push(NoteRef::of(&note));
        }
        if life.exclude_from_search {
            overview.search_excluded_notes.push(NoteRef::of(&note));
        }
        if life.exclude_from_publish {
            overview.publish_excluded_notes.push(NoteRef::of(&note));
        }
        if life.archived {
            overview.archived_notes.push(NoteRef::of(&note));
        }
        if life.lock != LockMode::None {
            overview.locked_notes.push(LockedNote {
                id: note.id.to_string(),
                title: note.title.clone(),
                mode: life.lock,
                unlock_effective_at: unlock_request_effective_at(life, &book.config.privacy),
                unlock_target: life.unlock_request_target,
            });
        }
        if note.is_pin_locked() {
            overview.pin_locked_notes.push(NoteRef::of(&note));
        }
        if let Some(marked_at) = life.marked_for_deletion_at {
            overview.pending_deletion.push(PendingDeletion {
                id: note.id.to_string(),
                title: note.title.clone(),
                marked_at,
                // An unrepresentable due date means "never"; report the latest instant.
                purge_at: purge_due_at(marked_at, delay).unwrap_or(DateTime::<Utc>::MAX_UTC),
            });
        }
    }

    for category in book.store.categories()? {
        if category.hidden {
            overview.hidden_categories.push(category.name.clone());
        }
        if category.hide_tagged_notes {
            overview.notes_hidden_categories.push(category.name.clone());
        }
        if category.exclude_from_search {
            overview
                .search_excluded_categories
                .push(category.name.clone());
        }
        if category.exclude_from_publish {
            overview.publish_excluded_categories.push(category.name);
        }
    }

    // Stable ordering so the panel does not reshuffle between reads.
    overview.hidden_notes.sort_by(|a, b| a.title.cmp(&b.title));
    overview
        .search_excluded_notes
        .sort_by(|a, b| a.title.cmp(&b.title));
    overview
        .publish_excluded_notes
        .sort_by(|a, b| a.title.cmp(&b.title));
    overview
        .archived_notes
        .sort_by(|a, b| a.title.cmp(&b.title));
    overview.locked_notes.sort_by(|a, b| a.title.cmp(&b.title));
    overview
        .pending_deletion
        .sort_by(|a, b| a.purge_at.cmp(&b.purge_at));
    overview.hidden_categories.sort();
    overview.notes_hidden_categories.sort();
    overview.search_excluded_categories.sort();
    overview.publish_excluded_categories.sort();
    Ok(overview)
}

/// Whether a locked note's protected body may change right now, and why not if it cannot. Pure
/// over its inputs so the policy is unit-testable without a clock or a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeGate {
    /// Unlocked, or the lock's condition is satisfied — the edit/merge may proceed.
    Allowed,
    /// `UnlockDelay`: the proposed change must wait until this instant before it can merge.
    WaitUntil(DateTime<Utc>),
    /// `FactCheckGate`: a passing fact-check is required and was not supplied.
    NeedsFactCheck,
}

/// Evaluate a locked note's merge gate. `proposed_at` is when the change was proposed (a
/// proposal's creation time, or the edit time for a direct save); `fact_check_passed` reports
/// whether a passing fact-check accompanies the change. `None` lock ⇒ always [`MergeGate::Allowed`].
pub fn evaluate_merge_gate(
    lock: LockMode,
    proposed_at: DateTime<Utc>,
    fact_check_passed: bool,
    privacy: &crate::config::PrivacyConfig,
    now: DateTime<Utc>,
) -> MergeGate {
    match lock {
        LockMode::None => MergeGate::Allowed,
        LockMode::UnlockDelay => {
            let eligible_at = proposed_at + Duration::hours(privacy.unlock_delay_hours as i64);
            if now >= eligible_at {
                MergeGate::Allowed
            } else {
                MergeGate::WaitUntil(eligible_at)
            }
        }
        LockMode::FactCheckGate => {
            if fact_check_passed {
                MergeGate::Allowed
            } else {
                MergeGate::NeedsFactCheck
            }
        }
    }
}

/// Guard a change to a locked note, turning a non-[`MergeGate::Allowed`] gate into a typed
/// [`CoreError::Locked`] the UI can surface (with the unlock time / fact-check requirement).
///
/// The unlock delay runs from the later of `proposed_at` and when the lock took effect
/// (`lifecycle.lock_set_at`): a proposal written long before the lock must still wait the full
/// delay after the lock is set, or the lock would not protect against it at all.
pub fn guard_locked_merge(
    note: &Note,
    proposed_at: DateTime<Utc>,
    fact_check_passed: bool,
    privacy: &crate::config::PrivacyConfig,
    now: DateTime<Utc>,
) -> CoreResult<()> {
    let lifecycle = &note.metadata.lifecycle;
    let delay_starts_at = lifecycle
        .lock_set_at
        .map_or(proposed_at, |lock_set_at| lock_set_at.max(proposed_at));
    match evaluate_merge_gate(
        lifecycle.lock,
        delay_starts_at,
        fact_check_passed,
        privacy,
        now,
    ) {
        MergeGate::Allowed => Ok(()),
        MergeGate::WaitUntil(when) => Err(crate::error::CoreError::Locked(format!(
            "'{}' is locked with an unlock delay; the change can be merged after {}",
            note.title,
            when.to_rfc3339()
        ))),
        MergeGate::NeedsFactCheck => Err(crate::error::CoreError::Locked(format!(
            "'{}' requires a passing fact-check before its body can be rewritten",
            note.title
        ))),
    }
}

#[cfg(test)]
#[path = "lifecycle_tests/mod.rs"]
mod tests;
