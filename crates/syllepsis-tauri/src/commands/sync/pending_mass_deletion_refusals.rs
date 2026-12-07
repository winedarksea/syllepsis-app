//! The latest unanswered mass-deletion refusal per (provider, book id).
//!
//! Two jobs share this record. Background auto-sync re-plans every interval, so an unanswered
//! refusal is emitted from the background only when it differs from the one recorded (no dialog
//! every 15 minutes). And because that hides repeats — and an emitted event may never reach a
//! listener — the record is also the persistent "sync paused" state the Settings sync panel
//! queries ([`pending_mass_deletion_refusals`]) to show a banner and reopen the dialog.
//! A successful pass or Forget sync state clears it.

use std::collections::HashMap;
use std::sync::Mutex;

use syllepsis_core::sync::MassDeletionRefusal;

use crate::book_lock::lock_book;
use crate::state::AppState;

/// In memory only: after a restart the first refusal is raised (and recorded) again, which is
/// what the user should see.
#[derive(Debug, Default)]
pub struct PendingMassDeletionRefusals {
    latest_refusal_by_provider_and_book: Mutex<HashMap<(String, String), MassDeletionRefusal>>,
}

impl PendingMassDeletionRefusals {
    /// Record `refusal` as the pending one for its provider and book. Returns whether it differs
    /// (by fingerprint) from the one recorded before, i.e. whether a background pass should emit it.
    pub fn record_and_report_if_new(&self, refusal: &MassDeletionRefusal) -> bool {
        let key = (refusal.provider.clone(), refusal.book_id.clone());
        let previous = self.locked().insert(key, refusal.clone());
        previous
            .map(|previous| previous.refusal_fingerprint)
            .as_deref()
            != Some(refusal.refusal_fingerprint.as_str())
    }

    /// A pass for `provider` and `book_id` completed (or its sync state was forgotten), so any
    /// refusal it recorded is settled: the next refusal, even with the same fingerprint, is news.
    pub fn clear(&self, provider: &str, book_id: &str) {
        self.locked()
            .remove(&(provider.to_string(), book_id.to_string()));
    }

    /// Every pending refusal for `book_id`, sorted by provider.
    pub fn for_book(&self, book_id: &str) -> Vec<MassDeletionRefusal> {
        let mut refusals: Vec<MassDeletionRefusal> = self
            .locked()
            .values()
            .filter(|refusal| refusal.book_id == book_id)
            .cloned()
            .collect();
        refusals.sort_by(|left, right| left.provider.cmp(&right.provider));
        refusals
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), MassDeletionRefusal>> {
        self.latest_refusal_by_provider_and_book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The unanswered mass-deletion refusals of the open notebook (empty when none is open), so the
/// UI can show "sync paused" and reopen the dialog even after the user cancelled it.
#[tauri::command]
pub fn pending_mass_deletion_refusals(state: tauri::State<AppState>) -> Vec<MassDeletionRefusal> {
    pending_refusals_of_open_book(&state)
}

pub(super) fn pending_refusals_of_open_book(state: &AppState) -> Vec<MassDeletionRefusal> {
    let open_book_id = lock_book(&state.book)
        .as_ref()
        .map(|book| book.metadata.book_id.clone());
    match open_book_id {
        Some(book_id) => state.pending_mass_deletion_refusals.for_book(&book_id),
        None => Vec::new(),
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
    fn the_same_refusal_is_emitted_once_until_it_changes_or_is_cleared() {
        let pending = PendingMassDeletionRefusals::default();
        assert!(pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
        assert!(!pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
        // A changed deletion set is news.
        assert!(pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f2")));
        assert!(!pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f2")));
        // A successful pass settles it: the same refusal later is shown again.
        pending.clear("dropbox", "book-1");
        assert!(pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f2")));
    }

    #[test]
    fn providers_and_books_are_tracked_separately() {
        let pending = PendingMassDeletionRefusals::default();
        assert!(pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
        assert!(pending.record_and_report_if_new(&refusal("onedrive", "book-1", "f1")));
        assert!(pending.record_and_report_if_new(&refusal("dropbox", "book-2", "f1")));
        pending.clear("onedrive", "book-1");
        assert!(!pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f1")));
    }

    #[test]
    fn the_latest_refusal_per_provider_is_kept_for_its_book_until_cleared() {
        let pending = PendingMassDeletionRefusals::default();
        pending.record_and_report_if_new(&refusal("onedrive", "book-1", "f1"));
        pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f1"));
        pending.record_and_report_if_new(&refusal("dropbox", "book-1", "f2"));
        pending.record_and_report_if_new(&refusal("dropbox", "book-2", "f3"));
        let fingerprints_of = |book_id: &str| -> Vec<(String, String)> {
            pending
                .for_book(book_id)
                .into_iter()
                .map(|refusal| (refusal.provider, refusal.refusal_fingerprint))
                .collect()
        };
        assert_eq!(
            fingerprints_of("book-1"),
            vec![
                ("dropbox".to_string(), "f2".to_string()),
                ("onedrive".to_string(), "f1".to_string()),
            ]
        );
        pending.clear("dropbox", "book-1");
        assert_eq!(
            fingerprints_of("book-1"),
            vec![("onedrive".to_string(), "f1".to_string())]
        );
        assert_eq!(fingerprints_of("book-2").len(), 1);
    }
}
