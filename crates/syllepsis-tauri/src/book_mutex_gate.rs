//! [`BookMutexGate`]: runs a sync pass's local writes inside the open-book mutex.
//!
//! Every editor save (`update_note`) runs wholly inside `with_book!`, so holding the same mutex
//! around each gated re-hash + write makes a save land fully before the check (the engine then
//! skips the write) or fully after the write (the save meets core's stale-baseline merge). The
//! pass itself still runs without the mutex — only the short local applies take it, never network
//! I/O — so the UI waits on disk writes at most.
//!
//! The mutex guards whichever book is open, which may not be the book being synced (the user can
//! switch books mid-pass). Taking it anyway is still correct: it serialises with every save, and
//! costs the other book's commands only the length of one local apply.
//!
//! Lock order: callers already hold `sync_lock`, and `sync_lock` → book is the app-wide order.
//! The engine's gated closures never lock the book themselves, so this cannot self-deadlock.

use std::sync::{Arc, Mutex};

use syllepsis_core::error::CoreResult;
use syllepsis_core::storage::Book;
use syllepsis_core::sync::LocalApplyGate;

use crate::book_lock::lock_book;

/// Holds a shared handle to `AppState::book` so it can outlive the borrow of the app state on
/// whatever thread runs the pass.
pub struct BookMutexGate {
    book_mutex: Arc<Mutex<Option<Book>>>,
}

impl BookMutexGate {
    pub fn new(book_mutex: Arc<Mutex<Option<Book>>>) -> Self {
        BookMutexGate { book_mutex }
    }
}

impl LocalApplyGate for BookMutexGate {
    fn run(&self, apply: &mut dyn FnMut() -> CoreResult<()>) -> CoreResult<()> {
        let _book_guard = lock_book(&self.book_mutex);
        apply()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_mutex_gate_holds_the_book_mutex_while_applying() {
        let book_mutex: Arc<Mutex<Option<Book>>> = Arc::new(Mutex::new(None));
        let gate = BookMutexGate::new(Arc::clone(&book_mutex));
        let mut ran = false;
        gate.run(&mut || {
            assert!(
                book_mutex.try_lock().is_err(),
                "a save must not get the book mutex while a local apply runs"
            );
            ran = true;
            Ok(())
        })
        .unwrap();
        assert!(ran);
        assert!(book_mutex.try_lock().is_ok(), "released after the apply");
    }
}
