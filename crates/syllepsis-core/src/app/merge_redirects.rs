//! Where a link to a merged note leads. A merge trashes its sources with
//! `lifecycle.merged_into: <target>`; while a source sits in the trash its own file carries the
//! pointer, and when the trash purge deletes it the pointer moves to `_redirects/<ulid>.json`.
//! Following either kind, hop by hop, reaches the note that now holds the text, even when the
//! target was itself merged again later.
//!
//! Resolution only answers "which note"; callers that serve the note to anyone (the REST/MCP API,
//! the publish) still apply their own privacy gate to the note it lands on, and the API also
//! refuses a chain that passes through a private merged note
//! ([`resolve_note_redirect_admitting`]).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::Note;
use crate::search::CategoryPrivacyFlags;
use crate::storage::{layout, write_atomic, Book};

/// `_redirects/<ulid>.json`: the `merged_into` pointer of a merged note the purge deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgedMergeRedirect {
    pub merged_into: NoteId,
    pub purged_at: DateTime<Utc>,
    /// The purged note was kept out of the API (hidden or search-excluded, by its own flags or a
    /// category) when it was deleted, so asking for its id must not reveal its merge target. A file
    /// without the field counts as private: fail closed.
    #[serde(default = "redirect_source_counts_as_private")]
    pub source_was_private: bool,
}

fn redirect_source_counts_as_private() -> bool {
    true
}

/// One merged hop of a redirect chain, offered to [`resolve_note_redirect_admitting`]'s check.
pub enum MergeRedirectHop<'a> {
    /// A merged note still in the trash.
    TrashedNote(&'a Note),
    /// A purged note's redirect file.
    PurgedRedirect(&'a PurgedMergeRedirect),
}

/// Whether a merged note would be kept out of the default (API) view if it were not in the trash:
/// its trash state is ignored, everything else (own and category-derived privacy) counts.
pub fn merged_note_is_private(category_privacy: &CategoryPrivacyFlags, note: &Note) -> bool {
    let mut untrashed = note.clone();
    untrashed.metadata.lifecycle.clear_trash_state_for_copy();
    !category_privacy.note_is_searchable_by_default(&untrashed)
}

/// What one id is, as far as redirect resolution cares.
enum RedirectStep {
    /// A note exists under this id and was not merged away: resolution stops here.
    Live,
    /// A note exists under this id (in the trash) and was merged into the carried id.
    MergedNote(NoteId),
    /// Only a purge-time redirect file is left under this id; it points at the carried id.
    PurgedRedirect(NoteId),
    /// No note and no redirect file under this id.
    Missing,
    /// The caller's admission check refused this hop: resolution answers nothing.
    Refused,
}

/// Persist `note`'s merge pointer before the purge deletes it, recording whether it was private
/// ([`merged_note_is_private`]). A note that was never merged writes nothing. Called before the
/// delete, so a failed write leaves the note (and its in-file pointer) in place rather than a
/// deleted note with no redirect.
pub fn write_purged_merge_redirect(
    book: &Book,
    note: &Note,
    category_privacy: &CategoryPrivacyFlags,
    now: DateTime<Utc>,
) -> CoreResult<()> {
    let Some(merged_into) = note.metadata.lifecycle.merged_into.clone() else {
        return Ok(());
    };
    let redirect = PurgedMergeRedirect {
        merged_into,
        purged_at: now,
        source_was_private: merged_note_is_private(category_privacy, note),
    };
    write_atomic(
        &layout::merge_redirect_path(&book.root, &note.id),
        &serde_json::to_vec_pretty(&redirect)?,
    )
}

/// The merge target recorded for a purged note, if `_redirects/` has one. A malformed file is an
/// error: guessing would send the link somewhere arbitrary.
fn read_purged_merge_redirect(book: &Book, id: &NoteId) -> CoreResult<Option<PurgedMergeRedirect>> {
    let path = layout::merge_redirect_path(&book.root, id);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice::<PurgedMergeRedirect>(&bytes)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// Resolve `id` to the note a link to it should open: the note itself when it was not merged,
/// else the end of its `merged_into` chain. `Ok(None)` when nothing exists under `id` at all.
///
/// If the chain runs into a note that no longer exists and left no redirect (it was deleted
/// outright), the last note of the chain that does exist is returned: that is where the text was
/// last seen, and it is still in the trash. A chain that loops or exceeds
/// `merge.redirect_hop_limit` is an error rather than an arbitrary pick.
pub fn resolve_note_redirect(book: &Book, id: &str) -> CoreResult<Option<NoteId>> {
    resolve_note_redirect_admitting(book, id, |_| true)
}

/// [`resolve_note_redirect`], answering `Ok(None)` as soon as `admit` refuses a merged hop (the
/// requested note itself included, when it was merged). The note the chain ends on is not
/// offered: the caller gates it as it gates any note.
pub fn resolve_note_redirect_admitting(
    book: &Book,
    id: &str,
    admit: impl Fn(MergeRedirectHop) -> bool,
) -> CoreResult<Option<NoteId>> {
    let start = NoteId::parse(id)?;
    follow_merge_redirects(&start, book.config.merge.redirect_hop_limit, |current| {
        Ok(match book.store.read_note_if_exists(current)? {
            Some(note) => match step_for_existing_note(&note) {
                RedirectStep::MergedNote(_) if !admit(MergeRedirectHop::TrashedNote(&note)) => {
                    RedirectStep::Refused
                }
                step => step,
            },
            None => match read_purged_merge_redirect(book, current)? {
                Some(redirect) if !admit(MergeRedirectHop::PurgedRedirect(&redirect)) => {
                    RedirectStep::Refused
                }
                Some(redirect) => RedirectStep::PurgedRedirect(redirect.merged_into),
                None => RedirectStep::Missing,
            },
        })
    })
}

/// [`resolve_note_redirect`] for a surface that shows only what the default view does: a chain
/// passing through a merged note that was private answers `Ok(None)`, since following it would
/// reveal where that note's text went. The note the chain ends on is still the caller's to gate.
pub(crate) fn resolve_note_redirect_through_public_merges(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
    id: &str,
) -> CoreResult<Option<NoteId>> {
    resolve_note_redirect_admitting(book, id, |hop| match hop {
        MergeRedirectHop::TrashedNote(note) => !merged_note_is_private(category_privacy, note),
        MergeRedirectHop::PurgedRedirect(redirect) => !redirect.source_was_private,
    })
}

/// Every note id from `start` along its merges, `start` and purged ones included, each once, and
/// whether the way could be followed to its end. For privacy clean-up, which must find a note
/// anywhere on the way: unlike [`resolve_note_redirect`] it has no hop limit, and a loop simply
/// ends it. An unreadable note or redirect stops it with the error and the ids found so far.
pub(crate) fn notes_along_merge_redirects(
    book: &Book,
    start: &NoteId,
) -> (Vec<NoteId>, CoreResult<()>) {
    let mut found: Vec<NoteId> = Vec::new();
    let mut next = Some(start.clone());
    while let Some(current) = next.take() {
        if found.iter().any(|seen| seen.same_identity(&current)) {
            break;
        }
        let step = merge_target_of(book, &current);
        found.push(current);
        match step {
            Ok(target) => next = target,
            Err(error) => return (found, Err(error)),
        }
    }
    (found, Ok(()))
}

/// The note `id` was merged into, read from its own file or the redirect its purge left.
fn merge_target_of(book: &Book, id: &NoteId) -> CoreResult<Option<NoteId>> {
    Ok(match book.store.read_note_if_exists(id)? {
        Some(note) => note.metadata.lifecycle.merged_into,
        None => read_purged_merge_redirect(book, id)?.map(|redirect| redirect.merged_into),
    })
}

fn step_for_existing_note(note: &Note) -> RedirectStep {
    match &note.metadata.lifecycle.merged_into {
        Some(next) => RedirectStep::MergedNote(next.clone()),
        None => RedirectStep::Live,
    }
}

/// Walk the chain from `start`. Shared by the on-disk resolver and the publish's in-memory one so
/// both apply the same hop cap, cycle guard and missing-note rule.
fn follow_merge_redirects(
    start: &NoteId,
    hop_limit: usize,
    mut step_for: impl FnMut(&NoteId) -> CoreResult<RedirectStep>,
) -> CoreResult<Option<NoteId>> {
    let mut visited_ulids: HashSet<String> = HashSet::new();
    let mut last_existing: Option<NoteId> = None;
    let mut current = start.clone();
    for _ in 0..=hop_limit {
        if !visited_ulids.insert(current.ulid().to_string()) {
            return Err(CoreError::InvalidBook(format!(
                "the merge redirects starting at {} loop back to {}",
                start.as_str(),
                current.as_str()
            )));
        }
        match step_for(&current)? {
            RedirectStep::Live => return Ok(Some(current)),
            RedirectStep::Missing => return Ok(last_existing),
            RedirectStep::Refused => return Ok(None),
            RedirectStep::MergedNote(next) => {
                last_existing = Some(current);
                current = next;
            }
            // A redirect file holds no text, so it never becomes the "last seen" note.
            RedirectStep::PurgedRedirect(next) => current = next,
        }
    }
    Err(CoreError::InvalidBook(format!(
        "the merge redirects starting at {} take more than {hop_limit} hops",
        start.as_str()
    )))
}

/// [`follow_merge_redirects`] for a merged source known only by its ulid and its first target.
/// The source → `first_target` hop counts against `hop_limit`, as it does when
/// [`resolve_note_redirect`] starts at the source, so the publish aliases a chain exactly when
/// the resolver would resolve it.
fn follow_merge_redirects_after_first_hop(
    first_target: &NoteId,
    hop_limit: usize,
    step_for: impl FnMut(&NoteId) -> CoreResult<RedirectStep>,
) -> CoreResult<Option<NoteId>> {
    match hop_limit.checked_sub(1) {
        Some(remaining_hops) => follow_merge_redirects(first_target, remaining_hops, step_for),
        None => Err(CoreError::InvalidBook(format!(
            "the merge redirect to {} takes more than {hop_limit} hops",
            first_target.as_str()
        ))),
    }
}

/// Source ulid → final target ulid for every merged note the publish might see a link to: the
/// trashed sources among `all_notes` and every purged redirect file. Links to a source then
/// resolve to the target's page when (and only when) the target itself is published.
///
/// An unreadable redirect file, or a chain that loops, is skipped with a warning: the link is
/// then dropped exactly as a link to a deleted note always was, and the publish still runs.
pub fn merge_redirect_aliases(
    book: &Book,
    all_notes: &[Note],
) -> CoreResult<HashMap<String, String>> {
    let merge_pointers: HashMap<String, Option<NoteId>> = all_notes
        .iter()
        .map(|note| {
            (
                note.id.ulid().to_string(),
                note.metadata.lifecycle.merged_into.clone(),
            )
        })
        .collect();
    merge_redirect_aliases_for_pointers(book, &merge_pointers)
}

/// [`merge_redirect_aliases`] over a reduced view of the store: every existing note's ulid and
/// its `merged_into`, for callers that keep that view cached instead of whole notes.
pub(crate) fn merge_redirect_aliases_for_pointers(
    book: &Book,
    merge_pointers: &HashMap<String, Option<NoteId>>,
) -> CoreResult<HashMap<String, String>> {
    let purged_redirects = read_all_purged_merge_redirects(book)?;
    let hop_limit = book.config.merge.redirect_hop_limit;
    let resolve_in_memory = |first_target: &NoteId| {
        follow_merge_redirects_after_first_hop(first_target, hop_limit, |current| {
            Ok(match merge_pointers.get(current.ulid()) {
                Some(Some(next)) => RedirectStep::MergedNote(next.clone()),
                Some(None) => RedirectStep::Live,
                None => match purged_redirects.get(current.ulid()) {
                    Some(next) => RedirectStep::PurgedRedirect(next.clone()),
                    None => RedirectStep::Missing,
                },
            })
        })
    };

    // Each chain is walked from the merged note's own target: a purged source has no note id
    // left, only its ulid and the target its redirect file names. That first hop still counts
    // against the cap (`follow_merge_redirects_after_first_hop`).
    let chain_starts = merge_pointers
        .iter()
        .filter_map(|(ulid, merged_into)| {
            merged_into
                .as_ref()
                .map(|merged_into| (ulid.clone(), merged_into.clone()))
        })
        .chain(
            purged_redirects
                .iter()
                .map(|(ulid, merged_into)| (ulid.clone(), merged_into.clone())),
        );
    let mut aliases = HashMap::new();
    for (merged_ulid, chain_start) in chain_starts {
        match resolve_in_memory(&chain_start) {
            Ok(Some(target)) if target.ulid() != merged_ulid => {
                aliases.insert(merged_ulid, target.ulid().to_string());
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(error = %crate::log_redaction::loggable(&error), "skipping a merge redirect")
            }
        }
    }
    Ok(aliases)
}

/// Every `_redirects/<ulid>.json`, keyed by ulid. Unreadable files are skipped with a warning.
fn read_all_purged_merge_redirects(book: &Book) -> CoreResult<HashMap<String, NoteId>> {
    let directory = book.root.join(layout::REDIRECTS_DIR);
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(error.into()),
    };
    let mut redirects = HashMap::new();
    for entry in entries {
        let path = entry?.path();
        let Some(ulid) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".json"))
        else {
            continue;
        };
        let parsed = std::fs::read(&path)
            .map_err(CoreError::from)
            .and_then(|bytes| Ok(serde_json::from_slice::<PurgedMergeRedirect>(&bytes)?));
        match parsed {
            Ok(redirect) => {
                redirects.insert(ulid.to_string(), redirect.merged_into);
            }
            Err(error) => {
                tracing::warn!(file = %crate::log_redaction::loggable_file_name(&path), error = %crate::log_redaction::loggable(&error), "skipping unreadable merge redirect")
            }
        }
    }
    Ok(redirects)
}

#[cfg(test)]
#[path = "merge_redirects_tests.rs"]
mod tests;
