//! The book cover emoji (`_book.md` `cover`), read by the Book View header and set in Settings.

use tauri::{AppHandle, State};

use syllepsis_core::app::book_cover;
use syllepsis_core::storage::Book;

use crate::book_lock::{lock_book, with_book_on_worker, NO_BOOK_OPEN_MESSAGE};
use crate::state::AppState;

const BOOK_NO_LONGER_OPEN_MESSAGE: &str = "the cover belongs to a book that is no longer open.";

/// The open book's cover emoji, or `None` when unset or not displayable (a legacy image path,
/// an over-long hand edit); see `syllepsis_core::app::book_cover`. `expected_book_id` is the
/// book the caller is showing: a read that races a book switch errors instead of returning the
/// other book's cover. On a worker: a sync command waiting for the book lock behind a
/// whole-book scan would freeze the Android WebView.
#[tauri::command]
pub async fn get_book_cover(
    app_handle: AppHandle,
    expected_book_id: String,
) -> Result<Option<String>, String> {
    with_book_on_worker(app_handle, move |_, _, book| {
        cover_of_expected_book(book, &expected_book_id)
    })
    .await
}

fn cover_of_expected_book(book: &Book, expected_book_id: &str) -> Result<Option<String>, String> {
    if book.metadata.book_id != expected_book_id {
        return Err(BOOK_NO_LONGER_OPEN_MESSAGE.to_string());
    }
    Ok(displayable_cover(book))
}

/// Set or clear (`None` or blank) the cover and return the saved value. `expected_book_id` is the
/// book the Settings screen was showing, so a save that races a book switch cannot write the
/// cover into the other book's `_book.md`.
#[tauri::command]
pub fn set_book_cover(
    state: State<'_, AppState>,
    expected_book_id: String,
    cover: Option<String>,
) -> Result<Option<String>, String> {
    set_book_cover_impl(&state, &expected_book_id, cover)
}

fn set_book_cover_impl(
    state: &AppState,
    expected_book_id: &str,
    cover: Option<String>,
) -> Result<Option<String>, String> {
    let mut guard = lock_book(&state.book);
    let book = guard
        .as_mut()
        .ok_or_else(|| NO_BOOK_OPEN_MESSAGE.to_string())?;
    if book.metadata.book_id != expected_book_id {
        return Err(format!("Not saved: {BOOK_NO_LONGER_OPEN_MESSAGE}"));
    }
    book_cover::set_book_cover(book, cover).map_err(|error| error.to_string())
}

fn displayable_cover(book: &Book) -> Option<String> {
    book_cover::displayable_book_cover(&book.metadata).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_book() -> (tempfile::TempDir, AppState, String) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Cover Book").unwrap();
        let book_id = book.metadata.book_id.clone();
        let state = AppState::new();
        *lock_book(&state.book) = Some(book);
        (dir, state, book_id)
    }

    #[test]
    fn set_then_read_the_cover() {
        let (_dir, state, book_id) = state_with_book();
        let saved = set_book_cover_impl(&state, &book_id, Some("🌲".into())).unwrap();
        assert_eq!(saved.as_deref(), Some("🌲"));
        let guard = lock_book(&state.book);
        assert_eq!(
            displayable_cover(guard.as_ref().unwrap()).as_deref(),
            Some("🌲")
        );
    }

    #[test]
    fn a_read_for_another_book_is_refused() {
        let (_dir, state, book_id) = state_with_book();
        set_book_cover_impl(&state, &book_id, Some("🌲".into())).unwrap();
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        assert!(cover_of_expected_book(book, "other-book").is_err());
        assert_eq!(
            cover_of_expected_book(book, &book_id).unwrap().as_deref(),
            Some("🌲")
        );
    }

    #[test]
    fn a_save_for_another_book_is_refused() {
        let (_dir, state, _book_id) = state_with_book();
        assert!(set_book_cover_impl(&state, "other-book", Some("🌲".into())).is_err());
        let guard = lock_book(&state.book);
        assert_eq!(guard.as_ref().unwrap().metadata.cover, None);
    }
}
