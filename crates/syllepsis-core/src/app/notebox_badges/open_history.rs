//! Device-local note open history for the Evergreen and Dusty badges: per note, the recent open
//! times (pruned to the Evergreen window) and the last open. Kept in the app data dir, one file
//! per book, never in note files: it describes this device's reading, and writing it into the
//! book would turn every open into a synced change.
//!
//! The file is derived, non-note data, so a corrupt file is replaced by an empty history with a
//! warning instead of failing the open that tried to record into it. A file that cannot be read
//! right now is an error instead, so a transient failure never erases the history.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::config::NoteboxBadgesConfig;
use crate::error::CoreResult;
use crate::storage::write_atomic;

/// One note's opens on this device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteOpenRecord {
    /// Opens within the retention window, oldest first.
    #[serde(default)]
    pub recent_opens: Vec<DateTime<Utc>>,
    /// Kept after `recent_opens` is pruned empty: Dusty looks back years.
    pub last_opened: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteOpenHistory {
    /// Opens older than this many days are pruned when an open is recorded. Follows the book's
    /// `notebox_badges.evergreen_window_days` (see [`Self::adopt_retention_window`]); stored here
    /// because recording runs without the book (and its config) locked.
    retention_window_days: u32,
    /// By lowercase note ulid, so a rename keeps the history.
    #[serde(default)]
    notes: BTreeMap<String, NoteOpenRecord>,
}

impl Default for NoteOpenHistory {
    fn default() -> Self {
        NoteOpenHistory {
            retention_window_days: NoteboxBadgesConfig::default().evergreen_window_days,
            notes: BTreeMap::new(),
        }
    }
}

impl NoteOpenHistory {
    /// The history at `path`; empty when the file is missing, and empty with a warning when it
    /// does not parse (a corrupt file holds nothing worth keeping). Any other read error is
    /// returned: the file may be fine, and starting fresh would let the next save overwrite it.
    pub fn load(path: &Path) -> CoreResult<NoteOpenHistory> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(NoteOpenHistory::default())
            }
            Err(error) => return Err(error.into()),
        };
        Ok(match serde_json::from_slice::<NoteOpenHistory>(&bytes) {
            Ok(mut history) => {
                history.retention_window_days = history.retention_window_days.clamp(
                    *NoteboxBadgesConfig::EVERGREEN_WINDOW_DAYS_RANGE.start(),
                    *NoteboxBadgesConfig::EVERGREEN_WINDOW_DAYS_RANGE.end(),
                );
                history
            }
            Err(error) => {
                tracing::warn!(%error, "note open history does not parse; starting fresh");
                NoteOpenHistory::default()
            }
        })
    }

    /// Atomic, so a crash mid-write leaves the previous history rather than a corrupt file.
    pub fn save(&self, path: &Path) -> CoreResult<()> {
        write_atomic(path, &serde_json::to_vec(self)?)
    }

    /// Record one open of `note_ulid` at `now`, pruning that note's opens to the retention window
    /// and to the most opens any Evergreen threshold could need.
    pub fn record_open(&mut self, note_ulid: &str, now: DateTime<Utc>) {
        let retention_window = Duration::days(i64::from(self.retention_window_days));
        let record = self
            .notes
            .entry(note_ulid.to_ascii_lowercase())
            .or_insert_with(|| NoteOpenRecord {
                recent_opens: Vec::new(),
                last_opened: now,
            });
        record.recent_opens.push(now);
        record.last_opened = record.last_opened.max(now);
        prune_opens(&mut record.recent_opens, now, retention_window);
    }

    /// Follow the book's Evergreen window. Returns whether it changed (the caller then saves).
    /// Narrowing prunes every note now; widening keeps counting from what is still stored.
    pub fn adopt_retention_window(&mut self, window_days: u32, now: DateTime<Utc>) -> bool {
        if window_days == self.retention_window_days {
            return false;
        }
        self.retention_window_days = window_days;
        let retention_window = Duration::days(i64::from(window_days));
        for record in self.notes.values_mut() {
            prune_opens(&mut record.recent_opens, now, retention_window);
        }
        true
    }

    /// The lowercase ulids of every note with a record.
    pub fn recorded_note_ulids(&self) -> Vec<String> {
        self.notes.keys().cloned().collect()
    }

    /// Drop the records of notes for which `is_live_note_ulid` (given a lowercase ulid) is false:
    /// notes deleted here or by a sync peer would otherwise keep their history forever. Returns
    /// whether anything was dropped (the caller then saves).
    pub fn retain_live_notes(&mut self, is_live_note_ulid: impl Fn(&str) -> bool) -> bool {
        let records_before = self.notes.len();
        self.notes
            .retain(|note_ulid, _record| is_live_note_ulid(note_ulid));
        self.notes.len() != records_before
    }

    /// Opens of `note_ulid` no older than `window` before `now`.
    pub fn opens_within(&self, note_ulid: &str, now: DateTime<Utc>, window: Duration) -> usize {
        self.notes
            .get(&note_ulid.to_ascii_lowercase())
            .map_or(0, |record| {
                record
                    .recent_opens
                    .iter()
                    .filter(|opened_at| now - **opened_at <= window)
                    .count()
            })
    }

    /// The lowercase ulids of notes opened at least `min_opens` times within `window` before
    /// `now`: the Evergreen rule over the whole history.
    pub fn note_ulids_opened_at_least(
        &self,
        min_opens: usize,
        now: DateTime<Utc>,
        window: Duration,
    ) -> BTreeSet<String> {
        self.notes
            .keys()
            .filter(|note_ulid| self.opens_within(note_ulid, now, window) >= min_opens)
            .cloned()
            .collect()
    }

    pub fn last_opened(&self, note_ulid: &str) -> Option<DateTime<Utc>> {
        self.notes
            .get(&note_ulid.to_ascii_lowercase())
            .map(|record| record.last_opened)
    }

    #[cfg(test)]
    pub(crate) fn recent_opens(&self, note_ulid: &str) -> &[DateTime<Utc>] {
        self.notes
            .get(note_ulid)
            .map_or(&[], |record| record.recent_opens.as_slice())
    }
}

fn prune_opens(recent_opens: &mut Vec<DateTime<Utc>>, now: DateTime<Utc>, window: Duration) {
    recent_opens.retain(|opened_at| now - *opened_at <= window);
    recent_opens.sort();
    let most_opens_needed = *NoteboxBadgesConfig::EVERGREEN_MIN_OPENS_RANGE.end() as usize;
    if recent_opens.len() > most_opens_needed {
        recent_opens.drain(..recent_opens.len() - most_opens_needed);
    }
}

#[cfg(test)]
#[path = "open_history_tests.rs"]
mod tests;
