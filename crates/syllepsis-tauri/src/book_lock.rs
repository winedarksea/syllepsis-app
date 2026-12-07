//! Poison-recovering access to the open-book mutex, plus the `with_book!` command macro.
//!
//! Recovering from a poisoned book mutex is safe because the `Book` handle holds no in-memory
//! invariant that a panicking command could leave half-applied: the on-disk notes are the source
//! of truth and every store write is atomic on disk. Without recovery one panic in any command
//! would make every later command panic on `lock().unwrap()` until the app restarts.

use std::sync::{Mutex, MutexGuard};
use syllepsis_core::storage::Book;
use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// Lock the open-book mutex, recovering (and clearing) poison left by a panicked command.
///
/// Logs one `tracing::warn!` per recovery; the poison flag is cleared afterwards, so a single
/// panic produces a single warning rather than one per later command.
pub fn lock_book(book_mutex: &Mutex<Option<Book>>) -> MutexGuard<'_, Option<Book>> {
    match book_mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            tracing::warn!(
                "book mutex was poisoned by a panicked command; recovering (notes on disk are \
                 the source of truth)"
            );
            let guard = poisoned.into_inner();
            book_mutex.clear_poison();
            guard
        }
    }
}

/// Run `$body` with `$book: &Book` bound to the open book, or return `Err("no book is open")`.
///
/// Import in a command file with `use crate::book_lock::with_book;`.
macro_rules! with_book {
    ($state:expr, $book:ident, $body:expr) => {{
        let guard = $crate::book_lock::lock_book(&$state.book);
        match guard.as_ref() {
            None => Err("no book is open".to_string()),
            Some($book) => $body,
        }
    }};
}
pub(crate) use with_book;

/// Run `body` with the open book on a blocking worker thread rather than the main thread.
///
/// Tauri runs sync commands on the main thread, and on Android the WebView's JS thread waits in
/// the IPC bridge until the command returns, so a command that reads every note froze the UI for
/// its whole run (2–8 s each on a low-end phone with a 1.5k-note book). Use this for commands
/// that scan the book. The book mutex is still taken, so writes stay serialized with it.
pub async fn with_book_on_worker<T, F>(app_handle: AppHandle, body: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState, &Book) -> Result<T, String> + Send + 'static,
{
    run_on_worker(app_handle, move |app_handle, state| {
        with_book!(state, book, { body(app_handle, state, book) })
    })
    .await
}

/// [`with_book_on_worker`] without taking the book lock, for commands that take it themselves
/// (or take it more than once). A sync command that only waits for the lock freezes the UI too:
/// on Android it waits on the main thread while a worker's whole-book scan holds the lock.
pub async fn run_on_worker<T, F>(app_handle: AppHandle, body: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_handle.state::<AppState>();
        body(&app_handle, &state)
    })
    .await
    .map_err(|error| format!("book worker failed: {error}"))?
}

#[cfg(test)]
#[path = "book_lock_tests.rs"]
mod tests;
