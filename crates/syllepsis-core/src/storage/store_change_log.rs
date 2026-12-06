//! An ordered record of the notes one [`FsNoteStore`](super::FsNoteStore) wrote or removed, so an
//! in-memory derived cache (the search corpus) can refresh just those notes instead of rereading
//! the whole book.
//!
//! Why the store records this rather than trusting callers to invalidate: dozens of command paths
//! write notes, and one that forgot to invalidate would leave a note that just became private
//! (PIN-locked, excluded, hidden) in a cached search corpus. Recording at the single write seam
//! makes in-process writes impossible to miss. Changes made outside this store (another program,
//! the embedding worker's own `Book`) still need explicit invalidation by whoever sees them.
//!
//! Readers keep a [`StoreChangeCursor`]. A cursor from another store instance, or one older than
//! the retained entries, reads as a book-wide change, so a reader can never under-invalidate.

use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Entries kept before the oldest are dropped. A reader that falls further behind than this
/// rebuilds from scratch, which is always correct, just slower.
const STORE_CHANGE_LOG_RETAINED_ENTRIES: usize = 4096;

/// Distinguishes store instances: reopening a book makes a new store whose sequence restarts.
static NEXT_STORE_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq)]
enum StoreChange {
    /// A note file was written or removed; the note's ulid.
    Note(String),
    /// Categories changed or the note index was rescanned from disk: any note may differ.
    BookWide,
}

/// Where a reader is in one store's change log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreChangeCursor {
    store_instance_id: u64,
    next_sequence: u64,
}

/// What changed between a cursor and now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreChangesSince {
    /// Only these notes (by ulid) were written or removed; empty when nothing changed.
    NoteUlids(BTreeSet<String>),
    /// Anything may have changed: rebuild everything derived from this store.
    BookWide,
}

#[derive(Debug, Default)]
struct RetainedStoreChanges {
    next_sequence: u64,
    entries: VecDeque<(u64, StoreChange)>,
}

#[derive(Debug)]
pub struct StoreChangeLog {
    store_instance_id: u64,
    retained: Mutex<RetainedStoreChanges>,
}

impl Default for StoreChangeLog {
    fn default() -> Self {
        StoreChangeLog {
            store_instance_id: NEXT_STORE_INSTANCE_ID.fetch_add(1, Ordering::Relaxed),
            retained: Mutex::new(RetainedStoreChanges::default()),
        }
    }
}

impl StoreChangeLog {
    pub(super) fn record_note_change(&self, note_ulid: &str) {
        self.record(StoreChange::Note(note_ulid.to_string()));
    }

    pub(super) fn record_book_wide_change(&self) {
        self.record(StoreChange::BookWide);
    }

    /// A cursor at the current end of the log: changes recorded after this call are "since" it.
    pub fn cursor(&self) -> StoreChangeCursor {
        StoreChangeCursor {
            store_instance_id: self.store_instance_id,
            next_sequence: self.lock_retained().next_sequence,
        }
    }

    /// Changes recorded at or after `cursor`, and the cursor to read from next time.
    pub fn changes_since(
        &self,
        cursor: StoreChangeCursor,
    ) -> (StoreChangesSince, StoreChangeCursor) {
        let retained = self.lock_retained();
        let next_cursor = StoreChangeCursor {
            store_instance_id: self.store_instance_id,
            next_sequence: retained.next_sequence,
        };
        if cursor.store_instance_id != self.store_instance_id {
            return (StoreChangesSince::BookWide, next_cursor);
        }
        let oldest_retained_sequence = retained
            .entries
            .front()
            .map_or(retained.next_sequence, |(sequence, _)| *sequence);
        if cursor.next_sequence < oldest_retained_sequence {
            return (StoreChangesSince::BookWide, next_cursor);
        }
        let mut note_ulids = BTreeSet::new();
        for (_, change) in retained
            .entries
            .iter()
            .filter(|(sequence, _)| *sequence >= cursor.next_sequence)
        {
            match change {
                StoreChange::Note(note_ulid) => {
                    note_ulids.insert(note_ulid.clone());
                }
                StoreChange::BookWide => return (StoreChangesSince::BookWide, next_cursor),
            }
        }
        (StoreChangesSince::NoteUlids(note_ulids), next_cursor)
    }

    fn record(&self, change: StoreChange) {
        let mut retained = self.lock_retained();
        let sequence = retained.next_sequence;
        retained.next_sequence += 1;
        retained.entries.push_back((sequence, change));
        while retained.entries.len() > STORE_CHANGE_LOG_RETAINED_ENTRIES {
            retained.entries.pop_front();
        }
    }

    fn lock_retained(&self) -> std::sync::MutexGuard<'_, RetainedStoreChanges> {
        self.retained
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ulids(changes: StoreChangesSince) -> BTreeSet<String> {
        match changes {
            StoreChangesSince::NoteUlids(note_ulids) => note_ulids,
            StoreChangesSince::BookWide => panic!("expected note changes, got book-wide"),
        }
    }

    #[test]
    fn reports_only_notes_changed_after_the_cursor() {
        let log = StoreChangeLog::default();
        log.record_note_change("before");
        let cursor = log.cursor();
        log.record_note_change("a");
        log.record_note_change("b");
        log.record_note_change("a");
        let (changes, next_cursor) = log.changes_since(cursor);
        assert_eq!(ulids(changes), BTreeSet::from(["a".into(), "b".into()]));
        assert!(ulids(log.changes_since(next_cursor).0).is_empty());
    }

    #[test]
    fn book_wide_change_and_foreign_cursor_read_as_book_wide() {
        let log = StoreChangeLog::default();
        let cursor = log.cursor();
        log.record_note_change("a");
        log.record_book_wide_change();
        assert_eq!(log.changes_since(cursor).0, StoreChangesSince::BookWide);

        let other_store = StoreChangeLog::default();
        assert_eq!(
            other_store.changes_since(cursor).0,
            StoreChangesSince::BookWide
        );
    }

    #[test]
    fn a_reader_behind_the_retained_window_reads_as_book_wide() {
        let log = StoreChangeLog::default();
        let cursor = log.cursor();
        for index in 0..=STORE_CHANGE_LOG_RETAINED_ENTRIES {
            log.record_note_change(&index.to_string());
        }
        assert_eq!(log.changes_since(cursor).0, StoreChangesSince::BookWide);
    }
}
