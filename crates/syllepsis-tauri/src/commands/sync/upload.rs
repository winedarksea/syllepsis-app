//! "Sync now" / managed cloud upload and the background auto-sync loop.

use super::*;
use crate::book_lock::lock_book;
use crate::book_mutex_gate::BookMutexGate;

/// Payload of the `cloud-sync-finished` event emitted when a backgrounded "Sync now" completes.
#[derive(Debug, Clone, Serialize)]
pub struct CloudSyncFinished {
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<SyncReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[tauri::command]
pub fn sync_managed_cloud_now(app: AppHandle, provider: String) {
    // Run off the IPC worker so a slow network (or waiting for an in-flight pass) never ties it up;
    // the book lock is released during I/O (see `upload_book_to_cloud_inner`), so the UI stays
    // responsive. Report back via an event instead of a return value.
    tauri::async_runtime::spawn_blocking(move || {
        let result = {
            let state = app.state::<AppState>();
            upload_book_to_cloud_inner(&state, &provider, SyncPassTrigger::UserInitiated).and_then(
                |pass| {
                    notify_git_exclusion_refresh_failure_of_pass(&app, &pass);
                    mark_cloud_sync_provider_connected(&app, &provider, true)?;
                    set_active_cloud_provider_for_current_book(&state, &provider)?;
                    Ok(pass.report)
                },
            )
        };
        let payload = match result {
            Ok(report) => CloudSyncFinished {
                provider: provider.clone(),
                report: Some(report),
                error: None,
            },
            Err(error) => CloudSyncFinished {
                provider: provider.clone(),
                report: None,
                error: Some(error),
            },
        };
        if let Err(error) = app.emit("cloud-sync-finished", payload) {
            tracing::debug!(error = %error, "failed to emit cloud-sync-finished");
        }
    });
}

pub fn start_managed_cloud_auto_sync(app: AppHandle) {
    thread::spawn(move || loop {
        // Sync immediately on the first iteration (this is also the startup sync — the engine is
        // bidirectional, so one pass pulls remote changes), then poll on a relaxed cadence.
        {
            let state = app.state::<AppState>();
            if let Err(error) = sync_connected_managed_cloud_providers(&app, &state) {
                tracing::debug!(error = %error, "managed cloud auto-sync skipped");
            }
        }
        thread::sleep(MANAGED_CLOUD_AUTO_SYNC_INTERVAL);
    });
}

pub(crate) fn sync_connected_managed_cloud_providers(
    app: &AppHandle,
    state: &AppState,
) -> Result<(), String> {
    let Some(provider) = active_cloud_provider_for_current_book(state)? else {
        return Ok(());
    };
    let connected_provider_ids = load_cloud_sync_connection_markers(app)?;
    if !connected_provider_ids.contains(&provider) {
        return Ok(());
    }
    match upload_book_to_cloud_inner(state, &provider, SyncPassTrigger::Background) {
        Ok(pass) => {
            notify_git_exclusion_refresh_failure_of_pass(app, &pass);
            let report = pass.report;
            tracing::info!(
                provider = %provider,
                pushed = report.pushed.len(),
                pulled = report.pulled.len(),
                merged = report.merged.len(),
                conflicted = report.conflicted.len(),
                deferred = report.deferred.len(),
                unreadable_index_fragments = report.unreadable_index_fragments.len(),
                "cloud auto-sync complete"
            )
        }
        Err(error)
            if error == "no book is open"
                || error == "sync is disabled"
                || error == SYNC_ALREADY_RUNNING_ERROR => {}
        Err(error) => return Err(format!("{provider}: {error}")),
    }
    Ok(())
}

/// Deferred paths are retried by the next pass; a fragment that stays unreadable makes every pass
/// download the files it would have priced, so both are worth a log line.
fn log_paths_needing_another_pass(provider: &str, report: &SyncReport) {
    for deferred in &report.deferred {
        tracing::info!(
            provider,
            path = %deferred.path,
            reason = ?deferred.reason,
            "cloud sync left a path for the next pass"
        );
    }
    for path in &report.persistently_deferred {
        tracing::warn!(
            provider,
            path = %path,
            "cloud sync has deferred this path pass after pass"
        );
    }
    for unreadable in &report.unreadable_index_fragments {
        tracing::warn!(
            provider,
            path = %unreadable.path,
            reason = %unreadable.reason,
            "cloud sync skipped an unreadable index fragment"
        );
    }
}

/// Whether a sync pass was requested by the user (wait for a running pass, then run) or by a
/// background trigger (coalesce: skip with [`SYNC_ALREADY_RUNNING_ERROR`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SyncPassTrigger {
    UserInitiated,
    Background,
}

/// A finished cloud pass. Its writes are committed, so a failed git-exclusion refresh after it is
/// carried here for the caller to show rather than failing the pass.
#[derive(Debug)]
pub(super) struct CompletedCloudSyncPass {
    pub(super) report: SyncReport,
    pub(super) git_exclusion_refresh_failure: Option<GitExclusionRefreshFailure>,
}

#[derive(Debug)]
pub(super) struct GitExclusionRefreshFailure {
    pub(super) book_root: PathBuf,
    pub(super) message: String,
}

fn notify_git_exclusion_refresh_failure_of_pass(app: &AppHandle, pass: &CompletedCloudSyncPass) {
    if let Some(failure) = &pass.git_exclusion_refresh_failure {
        crate::commands::publish::notify_git_exclusion_refresh_failed(
            app,
            &failure.book_root,
            failure.message.clone(),
        );
    }
}

pub(super) fn upload_book_to_cloud_inner(
    state: &AppState,
    provider: &str,
    trigger: SyncPassTrigger,
) -> Result<CompletedCloudSyncPass, String> {
    // A dedicated lock no UI command contends on; taken before the book mutex (see `sync_lock`).
    let _sync_guard = match trigger {
        SyncPassTrigger::UserInitiated => acquire_sync_lock_for_user_initiated_sync(state)?,
        SyncPassTrigger::Background => acquire_sync_lock_for_background_sync(state)?,
    };

    // Briefly lock the book only to snapshot what the engine needs (it operates on files, not the
    // `Book`), then drop the guard: credential refresh (network) and keychain reads below must not
    // stall every book command.
    let (root, book_id, sync_cfg, actor, author, remote_root) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        if !book.config.sync.enabled {
            return Err("sync is disabled".to_string());
        }
        let actor = syllepsis_core::sync::actor_id_for(&book.root).map_err(|e| e.to_string())?;
        let author = if book.config.sync.author.trim().is_empty() {
            actor.as_str().to_string()
        } else {
            book.config.sync.author.clone()
        };
        (
            book.root.clone(),
            book.metadata.book_id.clone(),
            book.config.sync.clone(),
            actor,
            author,
            cloud_book_sync_root(book),
        )
    };
    let store = opendal_sync_provider_for(state, provider, &remote_root)?;

    verify_remote_book_identity(&store, &book_id)?;
    // Run the sync with NO book lock held — this is what keeps the UI responsive. Only each local
    // apply takes the book mutex (`BookMutexGate`), so a concurrent editor save is never
    // overwritten by bytes computed before it landed.
    let report = SyncEngine::new_human_readable_remote(
        root,
        Box::new(store),
        actor,
        &sync_cfg,
        book_id.clone(),
        author,
    )
    .with_local_apply_gate(Arc::new(BookMutexGate::new(Arc::clone(&state.book))))
    .sync()
    .map_err(|e| e.to_string())?;
    log_paths_needing_another_pass(provider, &report);

    // Legacy managed-cloud cleanup (network I/O, but needs no book lock).
    if let Err(error) = delete_cloud_book_prefix(state, provider, &book_id) {
        tracing::debug!(
            provider = %provider,
            book_id = %book_id,
            error = %error,
            "legacy managed cloud cleanup skipped"
        );
    }

    // Re-lock briefly to refresh derived state — but only if the same book is still open (guard
    // against the user switching books mid-sync).
    let mut git_exclusion_refresh_failure = None;
    let guard = lock_book(&state.book);
    if let Some(book) = guard.as_ref() {
        if book.metadata.book_id == book_id {
            // Stays under the lock: it re-reads the index and rewrites `.gitignore` and the git
            // index from the book's withheld set, so it must not interleave with an editor save
            // changing it. Writes have committed, so a failure is carried out, not returned.
            git_exclusion_refresh_failure =
                crate::commands::publish::refresh_index_then_git_exclusion_after_committed_writes(
                    book,
                    "sync finished",
                )
                .map(|message| GitExclusionRefreshFailure {
                    book_root: book.root.clone(),
                    message,
                });
            syllepsis_core::app::sync::scrub_pack_history_after_sync_pass(book, &report);
            // A pass can change categories, config and many notes at once.
            state.local_ai.invalidate_cached_books();
            let _ = state.local_ai.enqueue_all_stale(book, false);
            state.invalidate_derived_caches(crate::state::CacheScope::All);
        }
    }
    drop(guard);
    Ok(CompletedCloudSyncPass {
        report,
        git_exclusion_refresh_failure,
    })
}
