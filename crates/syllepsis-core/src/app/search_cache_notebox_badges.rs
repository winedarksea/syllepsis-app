//! The Notebox badge index: per note in the store, the notes its body links to and the few
//! metadata fields the badge rules read, refreshed with the corpus from the same dirty-note
//! rereads, so asking for badges never rereads note bodies. The inbound-link counts derived from
//! it are rebuilt lazily after any change.
//!
//! What counts as an inbound link to a note:
//! - a `syllepsis://note/<id>` link or legacy `@<id>` mention in another note's body
//!   ([`crate::note_links::linked_note_ulids`]), counted once per linking note;
//! - a link to a merged note counts for the note it was merged into (`app::merge_redirects`);
//! - a note's link to itself does not count: it connects the note to nothing else;
//! - a PIN-locked note's body is ciphertext, so it contributes no links (even while unlocked
//!   this session, so the counts do not depend on the session state);
//! - a note in the trash contributes no links: it is on its way out of the book.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::{DateTime, Utc};

use super::{NoteReread, SearchCorpusCache};
use crate::app::commands::note_matches_visibility;
use crate::app::merge_redirects::merge_redirect_aliases_for_pointers;
use crate::app::notebox_badges::{is_orphan, NoteBadgeFacts};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Note, NoteVisibility};
use crate::note_links::linked_note_ulids;
use crate::storage::Book;

/// The Notebox lists a note in one of these; trash is never listed.
const NOTEBOX_LISTED_VISIBILITIES: [NoteVisibility; 3] = [
    NoteVisibility::Active,
    NoteVisibility::Archived,
    NoteVisibility::Hidden,
];

/// A note reduced to what the badges need.
struct BadgeIndexNote {
    /// The id as the Notebox lists it (the orphan filter returns ids, not ulids).
    note_id: String,
    /// The Notebox list that shows the note, `None` when no list does (trash, commentary).
    listed_visibility: Option<NoteVisibility>,
    linked_note_ulids: BTreeSet<String>,
    merged_into: Option<NoteId>,
    has_categories: bool,
    updated: DateTime<Utc>,
}

impl BadgeIndexNote {
    fn new(note: &Note) -> BadgeIndexNote {
        let contributes_links =
            !note.is_pin_locked() && note.metadata.lifecycle.marked_for_deletion_at.is_none();
        BadgeIndexNote {
            note_id: note.id.as_str().to_string(),
            listed_visibility: NOTEBOX_LISTED_VISIBILITIES
                .into_iter()
                .find(|visibility| note_matches_visibility(note, *visibility)),
            linked_note_ulids: if contributes_links {
                linked_note_ulids(&note.body)
            } else {
                BTreeSet::new()
            },
            merged_into: note.metadata.lifecycle.merged_into.clone(),
            has_categories: !note.categories.is_empty(),
            updated: note.metadata.dates.updated,
        }
    }
}

pub(super) struct NoteboxBadgeIndex {
    /// Every note in the store, by lowercase ulid (link targets are lowercased to match).
    notes: HashMap<String, BadgeIndexNote>,
    /// Note ulid → distinct linking notes. `None` until asked for after a change.
    inbound_link_counts: Option<Arc<HashMap<String, usize>>>,
}

impl NoteboxBadgeIndex {
    pub(super) fn from_all_notes(all_notes: &[Note]) -> NoteboxBadgeIndex {
        NoteboxBadgeIndex {
            notes: all_notes
                .iter()
                .map(|note| {
                    (
                        note.id.ulid().to_ascii_lowercase(),
                        BadgeIndexNote::new(note),
                    )
                })
                .collect(),
            inbound_link_counts: None,
        }
    }

    pub(super) fn apply_note_changes(&mut self, rereads: &[NoteReread]) {
        for (note_ulid, reread) in rereads {
            let note_ulid = note_ulid.to_ascii_lowercase();
            match reread {
                Some(note) => {
                    self.notes.insert(note_ulid, BadgeIndexNote::new(note));
                }
                None => {
                    self.notes.remove(&note_ulid);
                }
            }
        }
        if !rereads.is_empty() {
            self.inbound_link_counts = None;
        }
    }

    fn inbound_link_counts(&mut self, book: &Book) -> CoreResult<Arc<HashMap<String, usize>>> {
        if let Some(counts) = &self.inbound_link_counts {
            return Ok(Arc::clone(counts));
        }
        let counts = Arc::new(self.count_inbound_links(book)?);
        self.inbound_link_counts = Some(Arc::clone(&counts));
        Ok(counts)
    }

    fn count_inbound_links(&self, book: &Book) -> CoreResult<HashMap<String, usize>> {
        let merge_pointers: HashMap<String, Option<NoteId>> = self
            .notes
            .iter()
            .map(|(note_ulid, note)| (note_ulid.clone(), note.merged_into.clone()))
            .collect();
        let merge_aliases = merge_redirect_aliases_for_pointers(book, &merge_pointers)?;
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (source_ulid, source) in &self.notes {
            let resolved_targets: BTreeSet<&str> = source
                .linked_note_ulids
                .iter()
                .map(|linked_ulid| {
                    merge_aliases
                        .get(linked_ulid)
                        .map_or(linked_ulid.as_str(), String::as_str)
                })
                .filter(|target_ulid| *target_ulid != source_ulid.as_str())
                .collect();
            for target_ulid in resolved_targets {
                *counts.entry(target_ulid.to_string()).or_default() += 1;
            }
        }
        Ok(counts)
    }

    /// Ids, sorted, of the notes listed as one of `listed_visibilities` that the Orphan rule marks.
    fn orphan_note_ids(
        &mut self,
        book: &Book,
        listed_visibilities: &[NoteVisibility],
    ) -> CoreResult<Vec<String>> {
        let inbound_link_counts = self.inbound_link_counts(book)?;
        let mut note_ids: Vec<String> = self
            .notes
            .iter()
            .filter(|(_, note)| {
                note.listed_visibility
                    .is_some_and(|visibility| listed_visibilities.contains(&visibility))
            })
            .filter(|(note_ulid, note)| {
                let inbound_link_count = inbound_link_counts.get(*note_ulid).copied().unwrap_or(0);
                is_orphan(inbound_link_count, note.has_categories)
            })
            .map(|(_, note)| note.note_id.clone())
            .collect();
        note_ids.sort();
        Ok(note_ids)
    }

    /// Facts for each of `note_ulids` the store holds, keyed by ulid as given.
    fn facts_for(
        &mut self,
        book: &Book,
        note_ulids: &[&str],
    ) -> CoreResult<HashMap<String, NoteBadgeFacts>> {
        let inbound_link_counts = self.inbound_link_counts(book)?;
        Ok(note_ulids
            .iter()
            .filter_map(|note_ulid| {
                let lowercase_ulid = note_ulid.to_ascii_lowercase();
                let note = self.notes.get(&lowercase_ulid)?;
                Some((
                    note_ulid.to_string(),
                    NoteBadgeFacts {
                        inbound_link_count: inbound_link_counts
                            .get(&lowercase_ulid)
                            .copied()
                            .unwrap_or(0),
                        has_categories: note.has_categories,
                        updated: note.updated,
                    },
                ))
            })
            .collect())
    }
}

impl SearchCorpusCache {
    /// Refresh, then the ids of the orphan notes among `listed_visibilities` (sorted).
    pub fn notebox_orphan_note_ids(
        &self,
        book: &Book,
        listed_visibilities: &[NoteVisibility],
    ) -> CoreResult<Vec<String>> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        cached
            .notebox_badges
            .orphan_note_ids(book, listed_visibilities)
    }

    /// Refresh, then the badge facts for each of `note_ulids` the store holds, keyed by ulid as
    /// given. Notes the store does not hold are left out.
    pub fn notebox_badge_facts(
        &self,
        book: &Book,
        note_ulids: &[&str],
    ) -> CoreResult<HashMap<String, NoteBadgeFacts>> {
        let mut state = self.refreshed_state(book)?;
        let cached = state
            .cached
            .as_mut()
            .expect("refreshed state holds a corpus");
        cached.notebox_badges.facts_for(book, note_ulids)
    }
}

#[cfg(test)]
#[path = "search_cache_notebox_badges_tests.rs"]
mod tests;
