//! The unused-default-category cleanup that an editor save owes, run after the save returns.
//!
//! Why: the cleanup rescans the store and reads every note (~2 whole-book passes). Inside the sync
//! `update_note` command that ran on the main thread on every autosave that dropped a tag, holding
//! the Android WebView's JS thread and the book lock while the next note switch waited.
//!
//! It first scans on a private handle, off the book lock, and stops there when nothing is unused
//! (the usual case: the dropped tag is still used by other notes). Only when there is something to
//! delete does it take the lock, so a note switch right after a save rarely waits behind it.
//!
//! Safety: deletion decisions are made only under the book lock, by a fresh scan, exactly like a
//! save, so they see every save that landed before and none can land mid-scan; a category a newer
//! save references is never deleted. The private pre-scan can only skip a pass: a save that drops
//! a reference after it queues another one (the flag is cleared before the pre-scan).

use std::sync::atomic::{AtomicBool, Ordering};

use syllepsis_core::app::commands as app;
use tauri::AppHandle;

use syllepsis_core::storage::Book;

use crate::book_lock::{lock_book, run_on_worker, with_book};
use crate::state::AppState;

/// Set while a cleanup job is queued but has not started its scan. One book is open at a time and
/// a job cleans whichever book is open when it runs, so a process-wide flag is enough.
static CLEANUP_JOB_QUEUED: AtomicBool = AtomicBool::new(false);

/// Queue one cleanup pass on a worker unless one is already queued. Several saves that drop tags
/// in a row (typing `#gar` → `#garden`) then cost one scan, not one each.
pub(crate) fn schedule_deferred_category_cleanup(app_handle: &AppHandle) {
    if CLEANUP_JOB_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app_handle = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        let result = run_on_worker(app_handle, |_, state| run_category_cleanup_job(state)).await;
        if let Err(error) = result {
            tracing::warn!(error = %error, "deferred unused-category cleanup failed");
        }
    });
}

/// The job body: a pre-scan off the lock, then, only if it found something, one cleanup pass over
/// the open book under the book lock.
fn run_category_cleanup_job(state: &AppState) -> Result<(), String> {
    // Cleared before the scans, so a save that drops a tag during them queues another pass.
    CLEANUP_JOB_QUEUED.store(false, Ordering::SeqCst);
    let Some(book_root) = lock_book(&state.book)
        .as_ref()
        .map(|book| book.root.clone())
    else {
        return Ok(());
    };
    let private_book = Book::open(&book_root).map_err(|error| error.to_string())?;
    let unused_now =
        app::unused_default_category_names(&private_book).map_err(|error| error.to_string())?;
    if unused_now.is_empty() {
        return Ok(());
    }
    with_book!(state, book, {
        // Another book opened since the pre-scan: its own open maintenance covers it.
        if book.root != book_root {
            return Ok(());
        }
        app::cleanup_unused_default_categories(book).map_err(|error| error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use syllepsis_core::app::commands as app;
    use syllepsis_core::model::ObjectType;
    use syllepsis_core::storage::{Book, NoteStore};

    use super::run_category_cleanup_job;
    use crate::book_lock::lock_book;
    use crate::commands::notes::update_note_with_state;
    use crate::state::AppState;

    fn declared_category_names(state: &AppState) -> Vec<String> {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        book.store
            .categories()
            .unwrap()
            .into_iter()
            .map(|category| category.name)
            .collect()
    }

    #[test]
    fn a_save_that_drops_a_tag_leaves_the_category_to_the_deferred_job() {
        let dir = tempfile::tempdir().unwrap();
        // A body edit queues an embedding job, which needs a models directory.
        let book = Book::create(dir.path().join("book"), "Test")
            .unwrap()
            .with_models_root(dir.path().join("models"));
        let note = app::create_note(&book, ObjectType::Note, "typing", None).unwrap();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);

        let mut draft = note;
        draft.body = "about #gar".into();
        let saved = update_note_with_state(&state, draft).unwrap();
        assert!(!saved.category_cleanup_needed, "adding a tag drops nothing");

        let mut finished = saved.note;
        finished.body = "about #garden".into();
        let saved = update_note_with_state(&state, finished).unwrap();
        assert!(saved.category_cleanup_needed);
        assert!(declared_category_names(&state).contains(&"gar".to_string()));

        run_category_cleanup_job(&state).unwrap();
        let names = declared_category_names(&state);
        assert!(!names.contains(&"gar".to_string()), "{names:?}");
        assert!(names.contains(&"garden".to_string()), "{names:?}");
    }

    #[test]
    fn the_job_keeps_a_category_another_note_still_uses() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Test")
            .unwrap()
            .with_models_root(dir.path().join("models"));
        let note = app::create_note(&book, ObjectType::Note, "one", None).unwrap();
        let other = app::create_note(&book, ObjectType::Note, "two", None).unwrap();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);

        let mut tagged_other = other;
        tagged_other.body = "also #garden".into();
        update_note_with_state(&state, tagged_other).unwrap();
        let mut tagged = note;
        tagged.body = "about #garden".into();
        let saved = update_note_with_state(&state, tagged).unwrap();
        let mut untagged = saved.note;
        untagged.body = "about nothing".into();
        assert!(
            update_note_with_state(&state, untagged)
                .unwrap()
                .category_cleanup_needed
        );

        run_category_cleanup_job(&state).unwrap();
        let names = declared_category_names(&state);
        assert!(names.contains(&"garden".to_string()), "{names:?}");
    }
}
