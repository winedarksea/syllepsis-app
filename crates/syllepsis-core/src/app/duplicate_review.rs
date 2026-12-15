//! The duplicate review queue (decision 5): the diagnostics' near-duplicate and containment pairs,
//! minus pairs the user dismissed (while neither note changed since) and pairs whose notes already
//! link to each other, each labelled with both notes' book positions and which note a Merge keeps
//! and a Link annotates.
//!
//! Actions: [`dismiss_duplicate_pair`] writes a synced `_review/duplicate_dismissals/` file;
//! [`link_duplicate_pair`] appends a "See also" link through the normal save path. Both refuse a
//! note outside the default search corpus (hidden, excluded, PIN-locked, trashed, or withheld by a
//! category), answering as if it did not exist, so the queue's actions reveal no more than the
//! queue itself. Dismissals are deleted when either note is purged or PIN-locked
//! ([`crate::pinlock::sidecar_hygiene::purge_duplicate_dismissals`]).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::app::publish::publish_withheld_set;
use crate::app::search::category_privacy_flags;
use crate::error::{CoreError, CoreResult};
use crate::id::NoteId;
use crate::model::Note;
use crate::publish::withheld::PublishWithheldSet;
use crate::search::{CategoryPrivacyFlags, DuplicatePair, PairDirection};
use crate::sort::{BookPosition, BookPositionIndex};
use crate::storage::Book;

mod dismissals;
mod link;

pub use dismissals::{dismiss_duplicate_pair, DismissedNoteFingerprint, DuplicateDismissal};
pub use link::link_duplicate_pair;

/// One pair of the review queue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DuplicateReviewPair {
    #[serde(flatten)]
    pub pair: DuplicatePair,
    pub a_position: Option<BookPosition>,
    pub b_position: Option<BookPosition>,
    /// The note a Merge keeps: the container of a containment pair, else the longer body.
    pub merge_target_id: String,
    /// The note a Link appends "See also" to: the other one (the contained or shorter note),
    /// unless that would publish a withheld note's title ([`link_direction`]).
    pub link_from_id: String,
}

/// The review queue built from `duplicates` (the diagnostics' pairs, already limited to the gated
/// corpus). Each note is re-read and re-checked against the default search gate here too, since
/// the scan may predate a privacy change, and a pair naming a note that is gone is dropped.
pub fn duplicate_review_queue(
    book: &Book,
    positions: &BookPositionIndex,
    duplicates: Vec<DuplicatePair>,
) -> CoreResult<Vec<DuplicateReviewPair>> {
    let category_privacy = category_privacy_flags(book)?;
    let publish_withheld = publish_withheld_set(book, "review duplicates")?;
    let dismissals = dismissals::read_all_dismissals(book)?;
    let mut reviewable_notes: HashMap<String, Option<Note>> = HashMap::new();
    let mut queue = Vec::new();
    for pair in duplicates {
        for id in [&pair.a_id, &pair.b_id] {
            if !reviewable_notes.contains_key(id) {
                let note = read_reviewable_note_if_present(book, &category_privacy, id)?;
                reviewable_notes.insert(id.clone(), note);
            }
        }
        let (Some(Some(a_note)), Some(Some(b_note))) = (
            reviewable_notes.get(&pair.a_id),
            reviewable_notes.get(&pair.b_id),
        ) else {
            continue;
        };
        if dismissals::pair_is_dismissed(&dismissals, a_note, b_note)
            || link::notes_link_each_other(a_note, b_note)
        {
            continue;
        }
        let a_is_merge_target = a_is_merge_target(&pair, a_note, b_note);
        let (merge_target, other) = if a_is_merge_target {
            (a_note, b_note)
        } else {
            (b_note, a_note)
        };
        let (link_from, _) = link_direction(&publish_withheld, other, merge_target);
        queue.push(DuplicateReviewPair {
            a_position: positions.position_of(a_note.id.ulid()).cloned(),
            b_position: positions.position_of(b_note.id.ulid()).cloned(),
            merge_target_id: merge_target.id.to_string(),
            link_from_id: link_from.id.to_string(),
            pair,
        });
    }
    Ok(queue)
}

/// Whether note `a` of the pair should be the merge target: it holds `b`, or (no containment
/// direction) its body is at least as long, so the merge keeps the note with more context.
/// Which note a Link writes into, given the preferred `(from, to)`: reversed when the preferred
/// direction would put a publish-withheld note's title and id into a published note (the publish
/// renders the link text). Writing into the withheld note instead never leaks, so the reverse is
/// always safe; with both or neither withheld, the preference stands.
pub(super) fn link_direction<'note>(
    publish_withheld: &PublishWithheldSet,
    preferred_from: &'note Note,
    preferred_to: &'note Note,
) -> (&'note Note, &'note Note) {
    let leaks = publish_withheld.withholds_note(preferred_to)
        && !publish_withheld.withholds_note(preferred_from);
    if leaks {
        (preferred_to, preferred_from)
    } else {
        (preferred_from, preferred_to)
    }
}

fn a_is_merge_target(pair: &DuplicatePair, a_note: &Note, b_note: &Note) -> bool {
    match pair.direction {
        PairDirection::BInA => true,
        PairDirection::AInB => false,
        PairDirection::Mutual => a_note.body.len() >= b_note.body.len(),
    }
}

/// The note under `id` if it exists and is in the default search corpus; `None` otherwise.
fn read_reviewable_note_if_present(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
    id: &str,
) -> CoreResult<Option<Note>> {
    let note_id = NoteId::parse(id)?;
    Ok(book
        .store
        .read_note_if_exists(&note_id)?
        .filter(|note| note_is_reviewable(category_privacy, note)))
}

/// A note a review surface (the duplicate queue, open questions) may show or act on: in the default search corpus (which already leaves
/// out PIN-locked, hidden, excluded, trashed and category-withheld notes). The lock is checked
/// explicitly as well, since ciphertext must never be linked into or matched.
pub(crate) fn note_is_reviewable(category_privacy: &CategoryPrivacyFlags, note: &Note) -> bool {
    !note.is_pin_locked() && category_privacy.note_is_searchable_by_default(note)
}

/// [`read_reviewable_note_if_present`] for an action: a gated or missing note is refused as not
/// found, so the action reveals nothing about it.
fn read_reviewable_note_for_action(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
    id: &str,
) -> CoreResult<Note> {
    read_reviewable_note_if_present(book, category_privacy, id)?
        .ok_or_else(|| CoreError::NotFound(format!("note {id} is not in the review queue")))
}

/// Both notes of an action, refusing a pair of one note with itself.
fn read_reviewable_pair_for_action(
    book: &Book,
    first_id: &str,
    second_id: &str,
) -> CoreResult<(Note, Note)> {
    let category_privacy = category_privacy_flags(book)?;
    let first = read_reviewable_note_for_action(book, &category_privacy, first_id)?;
    let second = read_reviewable_note_for_action(book, &category_privacy, second_id)?;
    if first.id.same_identity(&second.id) {
        return Err(CoreError::InvalidBook(
            "a duplicate pair needs two different notes".to_string(),
        ));
    }
    Ok((first, second))
}

#[cfg(test)]
#[path = "duplicate_review_tests.rs"]
mod tests;
