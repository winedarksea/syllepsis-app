//! Notebox badges: Orphan (nothing links to the note and it has no category), Dusty (neither
//! edited nor opened on this device for `dusty_after_days`) and Evergreen (opened at least
//! `evergreen_min_opens` times within `evergreen_window_days`), per `notebox_badges` config.
//!
//! Inbound links come from the search cache's badge index (`search_cache_notebox_badges`), which
//! is refreshed with the corpus; opens come from the device-local [`NoteOpenHistory`].

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::config::NoteboxBadgesConfig;
use crate::id::NoteId;

pub mod open_history;

pub use open_history::NoteOpenHistory;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum NoteboxBadge {
    Orphan,
    Dusty,
    Evergreen,
}

/// What the badge rules need about one note from the book (no body).
#[derive(Debug, Clone, PartialEq)]
pub struct NoteBadgeFacts {
    /// Distinct other notes linking to this one (see the badge index for what counts).
    pub inbound_link_count: usize,
    pub has_categories: bool,
    /// `dates.updated`: the last edit, from whichever device made it.
    pub updated: DateTime<Utc>,
}

/// What the badge rules need about one note from this device's open history.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NoteOpenFacts {
    pub opens_within_evergreen_window: usize,
    pub last_opened: Option<DateTime<Utc>>,
}

impl NoteOpenFacts {
    pub fn from_history(
        history: &NoteOpenHistory,
        note_ulid: &str,
        cfg: &NoteboxBadgesConfig,
        now: DateTime<Utc>,
    ) -> NoteOpenFacts {
        NoteOpenFacts {
            opens_within_evergreen_window: history.opens_within(
                note_ulid,
                now,
                Duration::days(i64::from(cfg.evergreen_window_days)),
            ),
            last_opened: history.last_opened(note_ulid),
        }
    }
}

/// The Orphan rule, shared by the badge and the Notebox's "No incoming links or category" filter:
/// nothing links to the note and it has no category.
pub fn is_orphan(inbound_link_count: usize, has_categories: bool) -> bool {
    inbound_link_count == 0 && !has_categories
}

/// The badges one note earns, in display order. `cfg` must already be
/// [`sanitized`](NoteboxBadgesConfig::sanitized).
pub fn badges_for_note(
    book_facts: &NoteBadgeFacts,
    open_facts: &NoteOpenFacts,
    cfg: &NoteboxBadgesConfig,
    now: DateTime<Utc>,
) -> Vec<NoteboxBadge> {
    let mut badges = Vec::new();
    if is_orphan(book_facts.inbound_link_count, book_facts.has_categories) {
        badges.push(NoteboxBadge::Orphan);
    }
    let last_touched = open_facts
        .last_opened
        .map_or(book_facts.updated, |opened| opened.max(book_facts.updated));
    if now - last_touched > Duration::days(i64::from(cfg.dusty_after_days)) {
        badges.push(NoteboxBadge::Dusty);
    }
    if open_facts.opens_within_evergreen_window >= cfg.evergreen_min_opens as usize {
        badges.push(NoteboxBadge::Evergreen);
    }
    badges
}

/// Badges for each requested note id the book holds (`book_facts` is keyed by ulid, as the
/// badge index returns it). A note with no badge maps to an empty list, so the caller can tell
/// "no badges" from "not in the book".
pub fn badges_by_note_id(
    requested_note_ids: &[NoteId],
    book_facts: &HashMap<String, NoteBadgeFacts>,
    history: &NoteOpenHistory,
    cfg: &NoteboxBadgesConfig,
    now: DateTime<Utc>,
) -> HashMap<String, Vec<NoteboxBadge>> {
    requested_note_ids
        .iter()
        .filter_map(|note_id| {
            let facts = book_facts.get(note_id.ulid())?;
            let open_facts = NoteOpenFacts::from_history(history, note_id.ulid(), cfg, now);
            Some((
                note_id.as_str().to_string(),
                badges_for_note(facts, &open_facts, cfg, now),
            ))
        })
        .collect()
}

#[cfg(test)]
#[path = "notebox_badges_tests.rs"]
mod tests;
