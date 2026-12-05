//! The one gate every sync pass (cloud upload, folder sync, open-time engine runs) goes through.
//!
//! Lock order: take `sync_lock` BEFORE the book mutex, never the reverse, so a pass waiting here
//! never holds the book and a UI command never waits on a sync.

use std::sync::{Mutex, MutexGuard, TryLockError};

use super::*;

/// Returned (as the error string) when another pass still holds `sync_lock`. Distinct from any
/// success so the UI never shows "Up to date" for a pass that did nothing.
pub const SYNC_ALREADY_RUNNING_ERROR: &str =
    "another sync is already running; try again when it finishes";

/// Acquire `sync_lock`, waiting at most `max_wait_for_running_pass` for an in-flight pass.
/// `Duration::ZERO` means "skip if busy". A poisoned lock guards `()`, so there is no shared state
/// to be inconsistent; recover it.
pub(crate) fn acquire_sync_lock(
    sync_lock: &Mutex<()>,
    max_wait_for_running_pass: Duration,
) -> Result<MutexGuard<'_, ()>, String> {
    let deadline = Instant::now() + max_wait_for_running_pass;
    loop {
        match sync_lock.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(poisoned)) => {
                tracing::warn!("sync_lock was poisoned by a previous panic; recovering");
                return Ok(poisoned.into_inner());
            }
            Err(TryLockError::WouldBlock) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err(SYNC_ALREADY_RUNNING_ERROR.to_string());
                }
                thread::sleep(SYNC_LOCK_TIMING.sync_lock_poll_interval.min(deadline - now));
            }
        }
    }
}

/// For a sync the user explicitly asked for: wait for a running pass, then run.
pub(crate) fn acquire_sync_lock_for_user_initiated_sync(
    state: &AppState,
) -> Result<MutexGuard<'_, ()>, String> {
    acquire_sync_lock(
        &state.sync_lock,
        SYNC_LOCK_TIMING.user_initiated_sync_max_wait_for_running_pass,
    )
}

/// For background passes: coalesce with a running pass instead of queueing behind it.
pub(crate) fn acquire_sync_lock_for_background_sync(
    state: &AppState,
) -> Result<MutexGuard<'_, ()>, String> {
    acquire_sync_lock(
        &state.sync_lock,
        SYNC_LOCK_TIMING.background_sync_max_wait_for_running_pass,
    )
}
