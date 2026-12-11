//! The device-local note open history ([`NoteOpenHistory`]) of the open book, one file per book
//! (`<app data>/note-open-history/<book_id>.json`).
//!
//! Recording an open must not wait for the book lock (a whole-book scan can hold it for seconds
//! on a phone), so the registry tracks the open book's id itself and has its own mutex. Lock
//! order when both are needed: the book lock first, then this one.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use chrono::{DateTime, Utc};
use syllepsis_core::app::notebox_badges::NoteOpenHistory;
use syllepsis_core::id::NoteId;

use crate::book_lock::NO_BOOK_OPEN_MESSAGE;

#[derive(Default)]
struct RegistryState {
    /// `None` when the app has no data directory (tests): history then lives in memory only.
    directory: Option<PathBuf>,
    open_book_id: Option<String>,
    loaded: Option<LoadedHistory>,
}

struct LoadedHistory {
    book_id: String,
    history: NoteOpenHistory,
}

#[derive(Default)]
pub struct NoteOpenHistoryRegistry {
    state: Mutex<RegistryState>,
}

impl NoteOpenHistoryRegistry {
    pub fn configure_directory(&self, directory: PathBuf) {
        let mut state = self.lock_state();
        state.directory = Some(directory);
        state.loaded = None;
    }

    /// Called (via `AppState::replace_open_book`) when a book opens: later opens are recorded for it.
    pub fn set_open_book(&self, book_id: &str) {
        self.lock_state().open_book_id = Some(book_id.to_string());
    }

    /// Called when the open book is closed: later opens are refused until another book opens.
    pub fn clear_open_book(&self) {
        self.lock_state().open_book_id = None;
    }

    /// Record one open of `note_id` in the open book's history and save it.
    pub fn record_open_in_open_book(
        &self,
        note_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let note_id = NoteId::parse(note_id).map_err(|error| error.to_string())?;
        let mut state = self.lock_state();
        let book_id = state
            .open_book_id
            .clone()
            .ok_or_else(|| NO_BOOK_OPEN_MESSAGE.to_string())?;
        let history_path = history_path(&state, &book_id)?;
        let history = loaded_history(&mut state, &book_id, &history_path)?;
        history.record_open(note_id.ulid(), now);
        save_history(history, &history_path)
    }

    /// Run `read` over `book_id`'s history after it adopts the book's Evergreen window (saved
    /// when that changed it).
    pub fn read_for_book<T>(
        &self,
        book_id: &str,
        evergreen_window_days: u32,
        now: DateTime<Utc>,
        read: impl FnOnce(&NoteOpenHistory) -> T,
    ) -> Result<T, String> {
        let mut state = self.lock_state();
        let history_path = history_path(&state, book_id)?;
        let history = loaded_history(&mut state, book_id, &history_path)?;
        if history.adopt_retention_window(evergreen_window_days, now) {
            save_history(history, &history_path)?;
        }
        Ok(read(history))
    }

    fn lock_state(&self) -> MutexGuard<'_, RegistryState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The history file for `book_id`, or `None` with no data directory. `book_id` comes from the
/// synced `_book.md`, so one that is not a plain file stem is refused rather than joined.
fn history_path(state: &RegistryState, book_id: &str) -> Result<Option<PathBuf>, String> {
    let is_plain_file_stem = !book_id.is_empty()
        && book_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'));
    if !is_plain_file_stem {
        return Err("the book id cannot name a note open history file".to_string());
    }
    Ok(state
        .directory
        .as_ref()
        .map(|directory| directory.join(format!("{book_id}.json"))))
}

/// `book_id`'s history, loading it on first use. A failed load is not cached, so the next call
/// retries, and nothing is saved over a file that could not be read.
fn loaded_history<'a>(
    state: &'a mut RegistryState,
    book_id: &str,
    history_path: &Option<PathBuf>,
) -> Result<&'a mut NoteOpenHistory, String> {
    let loaded_for_book = state
        .loaded
        .as_ref()
        .is_some_and(|loaded| loaded.book_id == book_id);
    if !loaded_for_book {
        let history = match history_path {
            Some(path) => NoteOpenHistory::load(path).map_err(|error| error.to_string())?,
            None => NoteOpenHistory::default(),
        };
        state.loaded = Some(LoadedHistory {
            book_id: book_id.to_string(),
            history,
        });
    }
    Ok(&mut state
        .loaded
        .as_mut()
        .expect("history was just loaded")
        .history)
}

fn save_history(history: &NoteOpenHistory, history_path: &Option<PathBuf>) -> Result<(), String> {
    match history_path {
        Some(path) => history.save(path).map_err(|error| error.to_string()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    const NOTE_ID: &str = "note-a-01jh5k3q2x9y8w7v6t5s4r3q2p";
    const NOTE_ULID: &str = "01jh5k3q2x9y8w7v6t5s4r3q2p";

    #[test]
    fn records_for_the_open_book_and_persists_across_registries() {
        let directory = tempfile::tempdir().unwrap();
        let registry = NoteOpenHistoryRegistry::default();
        registry.configure_directory(directory.path().to_path_buf());
        let now = Utc::now();
        assert!(registry.record_open_in_open_book(NOTE_ID, now).is_err());
        registry.set_open_book("book-1");
        registry.record_open_in_open_book(NOTE_ID, now).unwrap();
        registry.record_open_in_open_book(NOTE_ID, now).unwrap();

        let reopened = NoteOpenHistoryRegistry::default();
        reopened.configure_directory(directory.path().to_path_buf());
        let window = Duration::days(30);
        let opens = reopened
            .read_for_book("book-1", 30, now, |history| {
                history.opens_within(NOTE_ULID, now, window)
            })
            .unwrap();
        assert_eq!(opens, 2);
        let other_book_opens = reopened
            .read_for_book("book-2", 30, now, |history| {
                history.opens_within(NOTE_ULID, now, window)
            })
            .unwrap();
        assert_eq!(other_book_opens, 0);
    }

    #[test]
    fn an_unreadable_history_file_is_an_error_and_is_not_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        // A directory where the history file should be: reading fails with something other
        // than NotFound, as a transient I/O error would.
        std::fs::create_dir(directory.path().join("book-1.json")).unwrap();
        let registry = NoteOpenHistoryRegistry::default();
        registry.configure_directory(directory.path().to_path_buf());
        registry.set_open_book("book-1");
        assert!(registry
            .record_open_in_open_book(NOTE_ID, Utc::now())
            .is_err());
        assert!(registry
            .read_for_book("book-1", 30, Utc::now(), |_| ())
            .is_err());
        assert!(directory.path().join("book-1.json").is_dir());
    }

    #[test]
    fn refuses_a_book_id_that_is_not_a_plain_file_stem() {
        let registry = NoteOpenHistoryRegistry::default();
        registry.set_open_book("../escape");
        assert!(registry
            .record_open_in_open_book(NOTE_ID, Utc::now())
            .is_err());
    }
}
