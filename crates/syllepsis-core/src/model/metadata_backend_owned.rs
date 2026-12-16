//! Metadata the client never owns: unknown keys (at every nesting level) and lock state.
//!
//! The API boundary strips unknown keys so a client can neither drop nor forge them and so
//! arbitrary YAML never has to become JSON; a save that rebuilds a stored note from a DTO puts
//! them back from the stored copy. Lock state changes only through `app::lifecycle`, which
//! enforces the confirmation delay, so a stale or crafted DTO must not be able to touch it.

use super::{Lifecycle, Metadata};

impl Metadata {
    /// A copy with every unknown-key map cleared, at the top level and in each nested section, and
    /// without the task history, which only the backend reads.
    pub fn without_unknown_keys(&self) -> Metadata {
        let mut stripped = self.clone();
        stripped.extra.clear();
        stripped.classification.extra.clear();
        stripped.dates.extra.clear();
        for flex_date in stripped.dates.flex_dates_mut() {
            flex_date.extra.clear();
        }
        stripped.authorship.extra.clear();
        if let Some(fork) = stripped.fork.as_mut() {
            fork.extra.clear();
        }
        stripped.lifecycle.extra.clear();
        stripped.packs.extra.clear();
        stripped.kanban.extra.clear();
        stripped.origin.clear_unknown_keys();
        stripped.handoff.clear_unknown_keys();
        stripped.task_history.clear();
        stripped
    }

    /// Put back the unknown keys of `stored` (the copy on disk) at every level, replacing whatever
    /// this copy carries. An optional section (fork, a task date) that this copy no longer has
    /// takes its keys with it: the user removed the section.
    pub fn restore_unknown_keys_from(&mut self, stored: &Metadata) {
        self.extra = stored.extra.clone();
        self.classification.extra = stored.classification.extra.clone();
        self.dates.extra = stored.dates.extra.clone();
        let stored_flex_dates = [
            &stored.dates.scheduled,
            &stored.dates.started,
            &stored.dates.due,
            &stored.dates.completed,
        ];
        let own_flex_dates = [
            &mut self.dates.scheduled,
            &mut self.dates.started,
            &mut self.dates.due,
            &mut self.dates.completed,
        ];
        for (own, stored) in own_flex_dates.into_iter().zip(stored_flex_dates) {
            if let (Some(own), Some(stored)) = (own.as_mut(), stored.as_ref()) {
                own.extra = stored.extra.clone();
            }
        }
        self.authorship.extra = stored.authorship.extra.clone();
        if let (Some(own), Some(stored)) = (self.fork.as_mut(), stored.fork.as_ref()) {
            own.extra = stored.extra.clone();
        }
        self.lifecycle.extra = stored.lifecycle.extra.clone();
        self.packs.extra = stored.packs.extra.clone();
        self.kanban.extra = stored.kanban.extra.clone();
        self.origin.restore_unknown_keys_from(&stored.origin);
    }
}

impl super::DateMetadata {
    fn flex_dates_mut(&mut self) -> impl Iterator<Item = &mut super::FlexDate> {
        [
            &mut self.scheduled,
            &mut self.started,
            &mut self.due,
            &mut self.completed,
        ]
        .into_iter()
        .flatten()
    }
}

impl Lifecycle {
    /// Take every lock field from `stored`: the mode, when it was set, and any pending downgrade.
    pub fn keep_lock_state_from(&mut self, stored: &Lifecycle) {
        self.lock = stored.lock;
        self.lock_set_at = stored.lock_set_at;
        self.unlock_requested_at = stored.unlock_requested_at;
        self.unlock_request_target = stored.unlock_request_target;
    }
}
