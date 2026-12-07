//! Background auto-sync re-plans every interval, so an unanswered mass-deletion refusal would be
//! re-emitted (and the dialog re-opened) every 15 minutes. A refusal is emitted from the
//! background only when it differs from the last one shown for that provider and book.

use std::collections::HashMap;
use std::sync::Mutex;

use syllepsis_core::sync::MassDeletionRefusal;

/// The fingerprint of the last refusal shown per (provider, book id). In memory only: after a
/// restart the first background refusal is shown again, which is what the user should see.
#[derive(Debug, Default)]
pub struct MassDeletionRefusalEmitDeduplicator {
    last_shown_fingerprint_by_provider_and_book: Mutex<HashMap<(String, String), String>>,
}

impl MassDeletionRefusalEmitDeduplicator {
    /// Record `refusal` as shown. Returns whether it differs from the last refusal shown for its
    /// provider and book, i.e. whether a background pass should emit it.
    pub fn record_shown_and_report_if_new(&self, refusal: &MassDeletionRefusal) -> bool {
        let key = (refusal.provider.clone(), refusal.book_id.clone());
        let mut last_shown = self
            .last_shown_fingerprint_by_provider_and_book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = last_shown.insert(key, refusal.refusal_fingerprint.clone());
        previous.as_deref() != Some(refusal.refusal_fingerprint.as_str())
    }

    /// A pass for `provider` and `book_id` completed, so any refusal it showed is settled: the next
    /// refusal, even with the same fingerprint, is news.
    pub fn forget_after_successful_pass(&self, provider: &str, book_id: &str) {
        self.last_shown_fingerprint_by_provider_and_book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(provider.to_string(), book_id.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(provider: &str, book_id: &str, fingerprint: &str) -> MassDeletionRefusal {
        MassDeletionRefusal {
            book_id: book_id.into(),
            provider: provider.into(),
            resolved_remote_root: "/Syllepsis/book/".into(),
            refused_directions: Vec::new(),
            local_deletion_paths: Vec::new(),
            remote_deletion_paths: Vec::new(),
            local_deletion_count: 0,
            remote_deletion_count: 0,
            local_syncable_file_count: 0,
            remote_syncable_file_count: 0,
            refusal_fingerprint: fingerprint.into(),
        }
    }

    #[test]
    fn the_same_refusal_is_emitted_once_until_it_changes_or_a_pass_succeeds() {
        let emits = MassDeletionRefusalEmitDeduplicator::default();
        assert!(emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
        assert!(!emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
        // A changed deletion set is news.
        assert!(emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f2")));
        assert!(!emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f2")));
        // A successful pass settles it: the same refusal later is shown again.
        emits.forget_after_successful_pass("dropbox", "book-1");
        assert!(emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f2")));
    }

    #[test]
    fn providers_and_books_are_tracked_separately() {
        let emits = MassDeletionRefusalEmitDeduplicator::default();
        assert!(emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
        assert!(emits.record_shown_and_report_if_new(&refusal("onedrive", "book-1", "f1")));
        assert!(emits.record_shown_and_report_if_new(&refusal("dropbox", "book-2", "f1")));
        emits.forget_after_successful_pass("onedrive", "book-1");
        assert!(!emits.record_shown_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
    }
}
