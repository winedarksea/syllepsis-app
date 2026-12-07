//! Where a link to a merged note leads. A merge trashes its sources with
//! `lifecycle.merged_into: <target>`; while a source sits in the trash its own file carries the
//! pointer, and when the trash purge deletes it the pointer moves to `_redirects/<ulid>.json`.
//! Following either kind, hop by hop, reaches the note that now holds the text, even when the
//! target was itself merged again later.
//!
//! Resolution only answers "which note"; callers that serve the note to anyone (the REST/MCP API,
//! the publish) still apply their own privacy gate to the note it lands on.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::Note;
use crate::storage::{layout, write_atomic, Book};

/// `_redirects/<ulid>.json`: the `merged_into` pointer of a merged note the purge deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgedMergeRedirect {
    pub merged_into: NoteId,
    pub purged_at: DateTime<Utc>,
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
}

/// Persist `note`'s merge pointer before the purge deletes it. A note that was never merged
/// writes nothing. Called before the delete, so a failed write leaves the note (and its in-file
/// pointer) in place rather than a deleted note with no redirect.
pub fn write_purged_merge_redirect(book: &Book, note: &Note, now: DateTime<Utc>) -> CoreResult<()> {
    let Some(merged_into) = note.metadata.lifecycle.merged_into.clone() else {
        return Ok(());
    };
    let redirect = PurgedMergeRedirect {
        merged_into,
        purged_at: now,
    };
    write_atomic(
        &layout::merge_redirect_path(&book.root, &note.id),
        &serde_json::to_vec_pretty(&redirect)?,
    )
}

/// The merge target recorded for a purged note, if `_redirects/` has one. A malformed file is an
/// error: guessing would send the link somewhere arbitrary.
fn read_purged_merge_redirect(book: &Book, id: &NoteId) -> CoreResult<Option<NoteId>> {
    let path = layout::merge_redirect_path(&book.root, id);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(Some(
            serde_json::from_slice::<PurgedMergeRedirect>(&bytes)?.merged_into,
        )),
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
    let start = NoteId::parse(id)?;
    follow_merge_redirects(
        &start,
        book.config.merge.redirect_hop_limit,
        |current| match book.store.read_note_if_exists(current)? {
            Some(note) => Ok(step_for_existing_note(&note)),
            None => Ok(match read_purged_merge_redirect(book, current)? {
                Some(next) => RedirectStep::PurgedRedirect(next),
                None => RedirectStep::Missing,
            }),
        },
    )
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
    let notes_by_ulid: HashMap<&str, &Note> = all_notes.iter().map(|n| (n.id.ulid(), n)).collect();
    let purged_redirects = read_all_purged_merge_redirects(book)?;
    let hop_limit = book.config.merge.redirect_hop_limit;
    let resolve_in_memory = |start: &NoteId| {
        follow_merge_redirects(start, hop_limit, |current| {
            Ok(match notes_by_ulid.get(current.ulid()) {
                Some(note) => step_for_existing_note(note),
                None => match purged_redirects.get(current.ulid()) {
                    Some(next) => RedirectStep::PurgedRedirect(next.clone()),
                    None => RedirectStep::Missing,
                },
            })
        })
    };

    // A purged source has no note id left, only its ulid, so its chain is walked from the
    // target its redirect file names.
    let chain_starts = all_notes
        .iter()
        .filter(|note| note.metadata.lifecycle.merged_into.is_some())
        .map(|note| (note.id.ulid().to_string(), note.id.clone()))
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
            Err(error) => tracing::warn!("publish skips a merge redirect: {error}"),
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
            Err(error) => tracing::warn!("skipping unreadable {}: {error}", path.display()),
        }
    }
    Ok(redirects)
}

#[cfg(test)]
#[path = "merge_redirects_tests.rs"]
mod tests;
