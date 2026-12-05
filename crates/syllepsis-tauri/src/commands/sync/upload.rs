//! "Sync now" / managed cloud upload and the background auto-sync loop.

use super::*;
use crate::book_lock::lock_book;

#[tauri::command]
pub fn upload_book_to_cloud(
    app: AppHandle,
    state: State<AppState>,
    provider: String,
) -> Result<SyncReport, String> {
    let report = upload_book_to_cloud_inner(&state, &provider)?;
    mark_cloud_sync_provider_connected(&app, &provider, true)?;
    set_active_cloud_provider_for_current_book(&state, &provider)?;
    Ok(report)
}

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
    // Run off the IPC worker so a slow network never ties it up; the book lock is already released
    // during I/O (see `upload_book_to_cloud_inner`), so the UI stays responsive. Report back via an
    // event instead of a return value.
    tauri::async_runtime::spawn_blocking(move || {
        let result = {
            let state = app.state::<AppState>();
            upload_book_to_cloud_inner(&state, &provider).and_then(|report| {
                mark_cloud_sync_provider_connected(&app, &provider, true)?;
                set_active_cloud_provider_for_current_book(&state, &provider)?;
                Ok(report)
            })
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
    match upload_book_to_cloud_inner(state, &provider) {
        Ok(report) => tracing::info!(
            provider = %provider,
            pushed = report.pushed.len(),
            pulled = report.pulled.len(),
            merged = report.merged.len(),
            conflicted = report.conflicted.len(),
            "cloud auto-sync complete"
        ),
        Err(error) if error == "no book is open" || error == "sync is disabled" => {}
        Err(error) => return Err(format!("{provider}: {error}")),
    }
    Ok(())
}

fn upload_book_to_cloud_inner(state: &AppState, provider: &str) -> Result<SyncReport, String> {
    // Coalesce overlapping syncs: hold a dedicated lock no UI command contends on. If another sync
    // is already running, skip this one (an empty report) rather than queue behind it.
    let _sync_guard = match state.sync_lock.try_lock() {
        Ok(guard) => guard,
        // Another sync pass is in progress — skip rather than queue.
        Err(std::sync::TryLockError::WouldBlock) => return Ok(SyncReport::default()),
        // The lock was poisoned by a panic in a previous sync. The guard contents are `()` so
        // there is no inconsistent shared state to worry about; recover and proceed.
        Err(std::sync::TryLockError::Poisoned(e)) => {
            tracing::warn!("sync_lock was poisoned by a previous panic; recovering");
            e.into_inner()
        }
    };

    // Briefly lock the book only to snapshot what the engine needs (it operates on files, not the
    // `Book`), then drop the guard so no other Tauri command stalls during network I/O.
    let (root, book_id, sync_cfg, actor, store, author) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        if !book.config.sync.enabled {
            return Err("sync is disabled".to_string());
        }
        let store = opendal_sync_provider_for(state, provider, book)?;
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
            store,
            author,
        )
    };

    verify_remote_book_identity(&store, &book_id)?;
    // Run the sync with NO book lock held — this is what keeps the UI responsive.
    let report = SyncEngine::new_human_readable_remote(
        root,
        Box::new(store),
        actor,
        &sync_cfg,
        book_id.clone(),
        author,
    )
    .sync()
    .map_err(|e| e.to_string())?;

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
    let guard = lock_book(&state.book);
    if let Some(book) = guard.as_ref() {
        if book.metadata.book_id == book_id {
            book.store.refresh().map_err(|e| e.to_string())?;
            let _ = state.local_ai.enqueue_all_stale(book, false);
            state.invalidate_graph_corpus();
        }
    }
    Ok(report)
}
