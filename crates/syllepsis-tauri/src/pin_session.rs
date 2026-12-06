//! In-memory PIN-lock session for the currently open book (privacy-security.md "PIN-Locked
//! Notes"). Session state is process-only — it never persists — so the book is always relocked on
//! app restart.
//!
//! The session is bound to the `book_id` it was unlocked for. Every book-aware accessor
//! ([`PinSession::key_for_book`], [`PinSession::is_unlocked_for_book`]) clears a session that
//! belongs to a different book instead of handing its key out. That is what keeps a key from
//! leaking across a book switch even on a path that forgot to call [`PinSession::lock`] (opening a
//! downloaded cloud notebook, deleting the current book): locking a note in the new book with the
//! old book's key would stamp it with a `key_id` no PIN of the new book can reproduce.
//!
//! Time is passed in explicitly (`SystemTime`, not a bare `Instant::now()` call inside the type) so
//! tests can fast-forward the idle clock without sleeping; the 30s relock-poll task in `lib.rs`
//! setup is the only real caller that supplies `SystemTime::now()`.

use std::time::SystemTime;

use syllepsis_core::pinlock::BookKey;

/// Whether a key is currently held, for which book, and how long it's been idle.
pub struct PinSession {
    key: Option<BookKey>,
    book_id: Option<String>,
    last_activity: Option<SystemTime>,
}

impl PinSession {
    pub fn new() -> Self {
        PinSession {
            key: None,
            book_id: None,
            last_activity: None,
        }
    }

    /// Unlock (or refresh) the session with a key verified for the book `book_id`.
    pub fn unlock(&mut self, key: BookKey, book_id: impl Into<String>, now: SystemTime) {
        self.key = Some(key);
        self.book_id = Some(book_id.into());
        self.last_activity = Some(now);
    }

    /// Relock: drop the key. Zeroizes on drop via `BookKey`'s `Zeroizing` field.
    pub fn lock(&mut self) {
        self.key = None;
        self.book_id = None;
        self.last_activity = None;
    }

    /// Record activity against an already-unlocked session (a read/save of a locked note). A
    /// locked session has nothing to touch.
    pub fn touch(&mut self, now: SystemTime) {
        if self.key.is_some() {
            self.last_activity = Some(now);
        }
    }

    /// The key, only if it was unlocked for `open_book_id`. A session bound to any other book is
    /// cleared on the spot, so a stale key can never be used against the wrong book.
    pub fn key_for_book(&mut self, open_book_id: &str) -> Option<&BookKey> {
        self.forget_unless_bound_to(Some(open_book_id));
        self.key.as_ref()
    }

    /// Whether the session is unlocked for `open_book_id` (clearing it if bound elsewhere).
    pub fn is_unlocked_for_book(&mut self, open_book_id: &str) -> bool {
        self.key_for_book(open_book_id).is_some()
    }

    /// Clear the session unless it is bound to `open_book_id` (`None` = no book open). Returns
    /// whether an unlocked session was cleared, so the caller can notify the UI.
    pub fn forget_unless_bound_to(&mut self, open_book_id: Option<&str>) -> bool {
        if self.key.is_none() || self.book_id.as_deref() == open_book_id {
            return false;
        }
        self.lock();
        true
    }

    /// The key without a book check. Only for callers that cannot see the open book; prefer
    /// [`Self::key_for_book`]. Safe against a stale key only because every core decrypt/encrypt
    /// path rejects a key whose `key_id` does not match the note or the book's keycheck.
    pub fn key(&self) -> Option<&BookKey> {
        self.key.as_ref()
    }

    /// Unlocked state without a book check; prefer [`Self::is_unlocked_for_book`].
    pub fn is_unlocked(&self) -> bool {
        self.key.is_some()
    }

    /// If unlocked and idle for at least `idle_minutes`, relock and return `true` (the caller emits
    /// `pin-session-changed`). A `0` timeout means "never auto-relock".
    pub fn relock_if_idle(&mut self, now: SystemTime, idle_minutes: u32) -> bool {
        if idle_minutes == 0 || self.key.is_none() {
            return false;
        }
        let Some(last) = self.last_activity else {
            return false;
        };
        let idle = now
            .duration_since(last)
            .unwrap_or(std::time::Duration::ZERO);
        if idle.as_secs() >= idle_minutes as u64 * 60 {
            self.lock();
            true
        } else {
            false
        }
    }
}

/// Where a queued job gets the PIN key at the moment it reads the note: the live session for one
/// book. Resolving late means a relock while the job waits in a queue refuses the locked note
/// instead of decrypting it with a key the user has since put away.
#[derive(Clone)]
pub struct PinKeySource {
    session: std::sync::Arc<std::sync::Mutex<PinSession>>,
    book_id: String,
}

impl PinKeySource {
    pub fn new(session: std::sync::Arc<std::sync::Mutex<PinSession>>, book_id: String) -> Self {
        PinKeySource { session, book_id }
    }

    /// The key if the session is unlocked for this book right now (counts as activity).
    pub fn current_key(&self) -> Option<BookKey> {
        let mut session = self.session.lock().unwrap();
        let key = session.key_for_book(&self.book_id).cloned();
        if key.is_some() {
            session.touch(SystemTime::now());
        }
        key
    }
}

impl Default for PinSession {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "pin_session_tests.rs"]
mod tests;
