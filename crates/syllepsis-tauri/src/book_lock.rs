//! Poison-recovering access to the open-book mutex, plus the `with_book!` command macro.
//!
//! Recovering from a poisoned book mutex is safe because the `Book` handle holds no in-memory
//! invariant that a panicking command could leave half-applied: the on-disk notes are the source
//! of truth and every store write is atomic on disk. Without recovery one panic in any command
//! would make every later command panic on `lock().unwrap()` until the app restarts.

use std::future::Future;
use std::ops::{Deref, DerefMut};
use std::panic::Location;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;
use syllepsis_core::storage::Book;
use tauri::{AppHandle, Manager};

use crate::book_lock_timing::{BookLockTimingGuard, BookLockTimingSample};
use crate::state::AppState;

/// Error returned by book-scoped commands when no book is open.
pub(crate) const NO_BOOK_OPEN_MESSAGE: &str = "no book is open";

/// Why an off-lock query (prepare under the book lock, scan unlocked, re-check under the lock)
/// failed. Typed so API callers can answer "no book" and "book changed" with their own status
/// instead of matching message strings; Tauri commands just use the message.
#[derive(Debug, PartialEq)]
pub(crate) enum OffLockQueryError {
    NoBookOpen,
    /// Another book was opened while the unlocked part ran; its results must not be returned.
    BookChanged,
    Failed(String),
}

impl OffLockQueryError {
    pub(crate) fn failed(error: impl std::fmt::Display) -> Self {
        OffLockQueryError::Failed(error.to_string())
    }
}

impl std::fmt::Display for OffLockQueryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OffLockQueryError::NoBookOpen => formatter.write_str(NO_BOOK_OPEN_MESSAGE),
            OffLockQueryError::BookChanged => {
                formatter.write_str("the open book changed while the query was running")
            }
            OffLockQueryError::Failed(message) => formatter.write_str(message),
        }
    }
}

impl From<OffLockQueryError> for String {
    fn from(error: OffLockQueryError) -> String {
        error.to_string()
    }
}

/// The open-book mutex guard plus a timer for how long the caller waited and held the lock.
///
/// Derefs to the `Option<Book>` it protects, so call sites use it like the bare guard. Fields drop
/// in declaration order: the mutex unlocks first, then the timer logs the hold time.
pub struct BookLockGuard<'a> {
    guard: MutexGuard<'a, Option<Book>>,
    timing: BookLockTimingGuard,
}

impl BookLockGuard<'_> {
    /// Wait and hold timings so far; used by tests to check the recorded caller location.
    pub fn timing_sample(&self) -> BookLockTimingSample {
        self.timing.sample()
    }
}

impl Deref for BookLockGuard<'_> {
    type Target = Option<Book>;

    fn deref(&self) -> &Option<Book> {
        &self.guard
    }
}

impl DerefMut for BookLockGuard<'_> {
    fn deref_mut(&mut self) -> &mut Option<Book> {
        &mut self.guard
    }
}

/// Lock the open-book mutex, recovering (and clearing) poison left by a panicked command.
///
/// Logs one `tracing::warn!` per recovery; the poison flag is cleared afterwards, so a single
/// panic produces a single warning rather than one per later command.
#[track_caller]
pub fn lock_book(book_mutex: &Mutex<Option<Book>>) -> BookLockGuard<'_> {
    lock_book_for_caller(Location::caller(), book_mutex)
}

/// [`lock_book`] with an explicit caller location. Needed on worker threads, where `#[track_caller]`
/// would report the worker instead of the command that queued it.
pub(crate) fn lock_book_for_caller<'a>(
    caller: &'static Location<'static>,
    book_mutex: &'a Mutex<Option<Book>>,
) -> BookLockGuard<'a> {
    let wait_started_at = Instant::now();
    let guard = match book_mutex.lock() {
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
    };
    // The hold timer starts only after acquisition, so wait and hold never overlap.
    let wait = wait_started_at.elapsed();
    BookLockGuard {
        guard,
        timing: BookLockTimingGuard::start(caller, wait),
    }
}

/// Run `$body` with `$book: &Book` bound to the open book, or return `Err("no book is open")`.
///
/// Import in a command file with `use crate::book_lock::with_book;`.
macro_rules! with_book {
    ($state:expr, $book:ident, $body:expr) => {{
        let guard = $crate::book_lock::lock_book(&$state.book);
        match guard.as_ref() {
            None => Err($crate::book_lock::NO_BOOK_OPEN_MESSAGE.to_string()),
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
///
/// Plain `fn` (not `async fn`) so `#[track_caller]` captures the command's location.
#[track_caller]
pub fn with_book_on_worker<T, F>(
    app_handle: AppHandle,
    body: F,
) -> impl Future<Output = Result<T, String>>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState, &Book) -> Result<T, String> + Send + 'static,
{
    let caller = Location::caller();
    run_on_worker_for_caller(caller, app_handle, move |app_handle, state| {
        let guard = lock_book_for_caller(caller, &state.book);
        match guard.as_ref() {
            None => Err(NO_BOOK_OPEN_MESSAGE.to_string()),
            Some(book) => body(app_handle, state, book),
        }
    })
}

/// [`with_book_on_worker`] without taking the book lock, for commands that take it themselves
/// (or take it more than once). A sync command that only waits for the lock freezes the UI too:
/// on Android it waits on the main thread while a worker's whole-book scan holds the lock.
///
/// Timing: `wait` is the spawn-to-start queueing delay and `hold` is the body's runtime.
#[track_caller]
pub fn run_on_worker<T, F>(
    app_handle: AppHandle,
    body: F,
) -> impl Future<Output = Result<T, String>>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> Result<T, String> + Send + 'static,
{
    run_on_worker_for_caller(Location::caller(), app_handle, body)
}

async fn run_on_worker_for_caller<T, F>(
    caller: &'static Location<'static>,
    app_handle: AppHandle,
    body: F,
) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> Result<T, String> + Send + 'static,
{
    let spawned_at = Instant::now();
    tauri::async_runtime::spawn_blocking(move || {
        let queue_wait = spawned_at.elapsed();
        let _timing = BookLockTimingGuard::start(caller, queue_wait);
        let state = app_handle.state::<AppState>();
        body(&app_handle, &state)
    })
    .await
    .map_err(|error| format!("book worker failed: {error}"))?
}

#[cfg(test)]
#[path = "book_lock_tests.rs"]
mod tests;
