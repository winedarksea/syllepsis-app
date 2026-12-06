//! What this process last wrote (or removed) at each book-relative path, so a file watcher can
//! tell the app's own writes from external edits without reacting to, and looping on, itself.
//!
//! Content-based on purpose: a timing window would misfile an external edit that lands right after
//! a save, while a hash comparison only calls a change "own" when the file still holds exactly the
//! bytes this process put there.

use std::collections::HashMap;
use std::sync::Mutex;

use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastOwnWrite {
    Content([u8; 32]),
    Removed,
}

#[derive(Debug, Default)]
pub struct OwnWriteLedger {
    last_own_write_by_relative_path: Mutex<HashMap<String, LastOwnWrite>>,
}

impl OwnWriteLedger {
    pub fn record_content(&self, relative_path: &str, bytes: &[u8]) {
        self.record(relative_path, LastOwnWrite::Content(content_digest(bytes)));
    }

    pub fn record_removal(&self, relative_path: &str) {
        self.record(relative_path, LastOwnWrite::Removed);
    }

    /// The path holds what this process last wrote there: the same bytes, or (for `None`, the
    /// file being absent) a removal by this process. A path this process never touched is never
    /// an own write.
    pub fn matches_current_state(&self, relative_path: &str, current_bytes: Option<&[u8]>) -> bool {
        let ledger = self
            .last_own_write_by_relative_path
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match (ledger.get(relative_path), current_bytes) {
            (Some(LastOwnWrite::Content(digest)), Some(bytes)) => *digest == content_digest(bytes),
            (Some(LastOwnWrite::Removed), None) => true,
            _ => false,
        }
    }

    fn record(&self, relative_path: &str, last_write: LastOwnWrite) {
        self.last_own_write_by_relative_path
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(relative_path.to_string(), last_write);
    }
}

fn content_digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_write_matches_only_identical_bytes() {
        let ledger = OwnWriteLedger::default();
        ledger.record_content("a.md", b"one");
        assert!(ledger.matches_current_state("a.md", Some(b"one")));
        assert!(!ledger.matches_current_state("a.md", Some(b"two")));
        assert!(!ledger.matches_current_state("a.md", None));
        assert!(!ledger.matches_current_state("b.md", Some(b"one")));
    }

    #[test]
    fn own_removal_matches_only_an_absent_file() {
        let ledger = OwnWriteLedger::default();
        ledger.record_removal("a.md");
        assert!(ledger.matches_current_state("a.md", None));
        assert!(!ledger.matches_current_state("a.md", Some(b"recreated elsewhere")));
    }
}
