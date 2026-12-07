//! Which text import preview the duplicate check is working for. Each preview (one mount of the
//! import view, one preview generation) names a scope; a request from a newer scope, or the view
//! leaving, supersedes the older one, and a check still embedding for it stops between items so
//! new edits do not queue behind stale work on the local AI worker.

use std::sync::Mutex;

#[derive(Default)]
pub struct ImportDuplicateCheckScope {
    current_scope_id: Mutex<Option<String>>,
}

impl ImportDuplicateCheckScope {
    /// Make `scope_id` the current scope (a no-op when it already is).
    pub fn enter(&self, scope_id: &str) {
        *self.lock() = Some(scope_id.to_string());
    }

    pub fn is_current(&self, scope_id: &str) -> bool {
        self.lock().as_deref() == Some(scope_id)
    }

    /// End `scope_id` if it is still current (a newer scope is left alone).
    pub fn leave(&self, scope_id: &str) {
        let mut current = self.lock();
        if current.as_deref() == Some(scope_id) {
            *current = None;
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.current_scope_id
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
