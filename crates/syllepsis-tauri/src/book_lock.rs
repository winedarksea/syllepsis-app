//! Poison-recovering access to the open-book mutex, plus the `with_book!` command macro.
//!
//! Recovering from a poisoned book mutex is safe because the `Book` handle holds no in-memory
//! invariant that a panicking command could leave half-applied: the on-disk notes are the source
//! of truth and every store write is atomic on disk. Without recovery one panic in any command
//! would make every later command panic on `lock().unwrap()` until the app restarts.

use std::sync::{Mutex, MutexGuard};
use syllepsis_core::storage::Book;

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

#[cfg(test)]
#[path = "book_lock_tests.rs"]
mod tests;
