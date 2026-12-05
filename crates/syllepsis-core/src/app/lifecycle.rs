//! Application command surface for the **privacy & lifecycle** policy (privacy-security.md):
//! marking content private/archived/locked, the delayed-deletion ("mark for deletion") flow with
//! its scheduled purge, vanishing notes, and the centralized policy overview that backs the
//! settings panel.
//!
//! The on-disk fields these act on ([`Lifecycle`](crate::model::metadata::Lifecycle),
//! [`LockMode`], and the per-category capability flags) shipped in Phase 1; this is the behavior
//! layer that finally reads them. Privacy is three independent capabilities (hidden /
//! exclude-from-search / exclude-from-publish) with `private` retained as a preset that sets all
//! three. Like the rest of [`crate::app`], every function is a framework-agnostic operation over a
//! [`Book`] the Tauri shell wraps as a command.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::app::dto::NoteDto;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::metadata::LockMode;
use crate::model::{Note, ObjectType};
use crate::storage::{Book, NoteStore};
use crate::sync::AssetRegistry;

/// One note awaiting permanent removal, with the moment its delay elapses so the UI can show a
/// countdown ("purges in 3 days") and offer restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDeletion {
    pub id: String,
    pub title: String,
    pub marked_at: DateTime<Utc>,
    pub purge_at: DateTime<Utc>,
}

/// A lightweight note reference for the policy lists (id + title only; the panel links out to the
/// full note).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
pub struct LockedNote {
    pub id: String,
    pub title: String,
    pub mode: LockMode,
}

/// The single "what is restricted in this book" snapshot the centralized policy view renders
/// (privacy-security.md "Centralized Policy View").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Categories whose notes are hidden from default views.
    pub hidden_categories: Vec<String>,
    /// Categories whose notes are excluded from search + RAG.
    pub search_excluded_categories: Vec<String>,
    /// Categories (and their notes) excluded from the publish.
    pub publish_excluded_categories: Vec<String>,
    pub unlock_delay_hours: u32,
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

/// Set a note's lock mode (`None`, `UnlockDelay`, or `FactCheckGate`).
pub fn set_note_lock(book: &Book, id: &str, mode: LockMode) -> CoreResult<NoteDto> {
    edit_note(book, id, |note| note.metadata.lifecycle.lock = mode)
}

/// Toggle a category's `private` **preset**: turns on (or off) all three independent capabilities at
/// once for the category — its notes are hidden from default views, excluded from search/RAG, and the
/// category file plus its notes are excluded from the git publish.
pub fn set_category_private(book: &Book, name: &str, private: bool) -> CoreResult<()> {
    edit_category(book, name, |category| {
        category.hidden = private;
        category.exclude_from_search = private;
        category.exclude_from_publish = private;
    })?;
    if private {
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(())
}

/// Toggle a category's `hidden` flag (its notes drop out of the main UI / default views).
pub fn set_category_hidden(book: &Book, name: &str, hidden: bool) -> CoreResult<()> {
    edit_category(book, name, |category| category.hidden = hidden)
}

/// Toggle a category's `exclude_from_search` flag (its notes drop out of search + RAG).
pub fn set_category_exclude_from_search(book: &Book, name: &str, exclude: bool) -> CoreResult<()> {
    edit_category(book, name, |category| {
        category.exclude_from_search = exclude
    })?;
    if exclude {
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(())
}

/// Toggle a category's `exclude_from_publish` flag (the category file + its notes are gitignored and
/// withheld from the publish).
pub fn set_category_exclude_from_publish(book: &Book, name: &str, exclude: bool) -> CoreResult<()> {
    edit_category(book, name, |category| {
        category.exclude_from_publish = exclude
    })
}

/// Load a category (or synthesize a default one when none exists), apply `mutate`, and persist.
/// The category counterpart of [`edit_note`].
fn edit_category(
    book: &Book,
    name: &str,
    mutate: impl FnOnce(&mut crate::model::Category),
) -> CoreResult<()> {
    // Only a missing file means "new category": any other read/parse error must surface, or the
    // write below would replace the user's parent/icon/long_name with a blank category.
    let mut category = match book.store.read_category(name) {
        Ok(category) => category,
        Err(CoreError::NotFound(_)) => crate::model::Category::new(name.to_string()),
        Err(error) => return Err(error),
    };
    mutate(&mut category);
    book.store.write_category(&category)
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

/// Permanently delete a first-class Picture/Drawing note and its tracked asset immediately.
pub fn delete_image_object_now(book: &Book, id: &str) -> CoreResult<()> {
    let id = NoteId::parse(id)?;
    let note = book.store.read_note(&id)?;
    if !matches!(note.object_type, ObjectType::Picture | ObjectType::Drawing) {
        return Err(CoreError::InvalidBook(
            "immediate asset deletion is only for picture and drawing notes".to_string(),
        ));
    }
    if let Some(asset) = &note.asset {
        if let Some(relative_path) = AssetRegistry::scan(&book.root)?.resolve(&asset.uuid) {
            let asset_path = book.root.join(relative_path);
            let sidecar_path = asset_path.with_file_name(format!(
                "{}.uuid",
                asset_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("asset")
            ));
            let _ = std::fs::remove_file(&asset_path);
            let _ = std::fs::remove_file(&sidecar_path);
        }
    }
    crate::app::commentary::delete_parent_commentary_now(book, note.id.as_str())?;
    book.delete_note(&id)?;
    crate::app::search::purge_note_from_index(book, &id)
}

/// Cancel a pending deletion, returning the note to active use.
pub fn restore_note(book: &Book, id: &str) -> CoreResult<NoteDto> {
    let updated = edit_note(book, id, |note| {
        note.metadata.lifecycle.marked_for_deletion_at = None
    })?;
    crate::app::commentary::restore_parent_commentary_from_deletion(book, id)?;
    Ok(updated)
}

/// Permanently remove every note whose deletion delay has elapsed or whose `vanish_at` has passed,
/// as of `now`. This is the scheduled purge the shell runs on startup (and the user can trigger).
/// Returns the ids actually removed. Driven by `now` rather than [`Utc::now`] so it is testable.
///
/// Inline images are left to [`crate::app::image_assets::delete_orphaned_assets`]: forks and
/// merges share asset files, and only that sweep checks every other note's references.
pub fn purge_expired(book: &Book, now: DateTime<Utc>) -> CoreResult<Vec<String>> {
    let delay = deletion_delay(book);
    let purged = purge_notes_where(book, |note| is_due_for_purge(note, delay, now))?;
    // Files a sync pass moved aside for a remote deletion share the same retention window; an
    // unrepresentable delay means "never purge", same as for notes.
    if let Some(retention) = delay {
        crate::sync::purge_expired_sync_trash(&book.root, retention, now)?;
    }
    Ok(purged)
}

/// [`purge_expired`] as of the current wall clock — the entry point the shell calls on startup or
/// from a "sweep now" action.
pub fn purge_expired_now(book: &Book) -> CoreResult<Vec<String>> {
    purge_expired(book, Utc::now())
}

/// Permanently remove every note that is marked for deletion, regardless of whether the
/// configured delay has elapsed. Used when the user explicitly requests immediate purge.
pub fn purge_all_trash(book: &Book) -> CoreResult<Vec<String>> {
    purge_notes_where(book, |note| {
        note.metadata.lifecycle.marked_for_deletion_at.is_some()
    })
}

/// Delete every note (then every commentary note) matching `is_due`. Each note is deleted before
/// its commentary, so a failure part-way leaves extra content behind for the next run rather than
/// a surviving note that has lost its commentary.
fn purge_notes_where(book: &Book, is_due: impl Fn(&Note) -> bool) -> CoreResult<Vec<String>> {
    let mut purged = Vec::new();
    for note in book.store.read_all_notes()? {
        if is_due(&note) {
            book.delete_note(&note.id)?;
            purged.push(note.id.to_string());
            crate::app::commentary::delete_parent_commentary_now(book, note.id.as_str())?;
        }
    }
    // Read after the parent pass, so commentary it already removed is not listed again.
    for note in book.read_all_commentary_notes()? {
        if is_due(&note) {
            book.delete_commentary_note(&note.id)?;
            purged.push(note.id.to_string());
        }
    }
    if !purged.is_empty() {
        crate::app::search::prune_unsearchable_index_rows(book)?;
    }
    Ok(purged)
}

/// The configured deletion delay, or `None` when it is too large to represent: such a delay means
/// "never purge" rather than a panic in the startup purge.
fn deletion_delay(book: &Book) -> Option<Duration> {
    Duration::try_days(i64::from(book.config.cleanup.deletion_delay_days))
}

/// When a note marked at `marked_at` becomes due, or `None` if that instant is unrepresentable
/// (i.e. never).
fn purge_due_at(marked_at: DateTime<Utc>, delay: Option<Duration>) -> Option<DateTime<Utc>> {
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
        search_excluded_categories: Vec::new(),
        publish_excluded_categories: Vec::new(),
        unlock_delay_hours: book.config.privacy.unlock_delay_hours,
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

/// Guard a body-replacing change to a locked note, turning a non-[`MergeGate::Allowed`] gate into a
/// typed [`CoreError::Locked`] the UI can surface (with the unlock time / fact-check requirement).
pub fn guard_locked_merge(
    note: &Note,
    proposed_at: DateTime<Utc>,
    fact_check_passed: bool,
    privacy: &crate::config::PrivacyConfig,
    now: DateTime<Utc>,
) -> CoreResult<()> {
    match evaluate_merge_gate(
        note.metadata.lifecycle.lock,
        proposed_at,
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
