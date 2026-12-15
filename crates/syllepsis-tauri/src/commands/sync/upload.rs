//! "Sync now" / managed cloud upload and the background auto-sync loop.

use super::*;
use crate::book_lock::lock_book;
use crate::book_mutex_gate::BookMutexGate;
use syllepsis_core::sync::{DeletionOverride, MassDeletionRefusal};

/// Payload of the `cloud-sync-finished` event, emitted when a backgrounded "Sync now" completes
/// and when a background pass is refused as a mass deletion (the user must answer that one).
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudSyncFinished {
    pub provider: String,
    /// The notebook the pass ran for (`None` when none was open), so the UI drops the outcome of
    /// a pass for a notebook it has since closed.
    pub book_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub report: Option<SyncReport>,
    /// Set on any failure, refusals included (their message), so existing error displays work.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub error: Option<String>,
    /// Set when the pass was refused as a mass deletion: no planned action was applied.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    pub mass_deletion_refusal: Option<Box<MassDeletionRefusal>>,
}

impl CloudSyncFinished {
    pub(super) fn from_pass_result(
        provider: &str,
        book_id: Option<String>,
        result: Result<SyncReport, SyncPassFailure>,
    ) -> Self {
        match result {
            Ok(report) => CloudSyncFinished {
                provider: provider.to_string(),
                book_id,
                report: Some(report),
                error: None,
                mass_deletion_refusal: None,
            },
            Err(failure) => CloudSyncFinished {
                provider: provider.to_string(),
                book_id,
                report: None,
                error: Some(failure.to_string()),
                mass_deletion_refusal: match failure {
                    SyncPassFailure::MassDeletionRefused(refusal) => Some(refusal),
                    SyncPassFailure::Message(_) => None,
                },
            },
        }
    }
}

pub(super) fn emit_cloud_sync_finished(app: &AppHandle, payload: CloudSyncFinished) {
    if let Err(error) = app.emit("cloud-sync-finished", payload) {
        tracing::warn!(error = %error, "failed to emit cloud-sync-finished");
    }
}

/// What a cloud pass is for, captured under one book lock so the pass, its provider and its
/// reported outcome all name the same notebook. The pass re-checks it before touching anything
/// (see [`upload_book_to_cloud_inner`]) and before refreshing derived state afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CloudSyncPassTarget {
    pub(super) book_id: String,
    pub(super) book_root: PathBuf,
    pub(super) provider: String,
}

impl CloudSyncPassTarget {
    fn is_book(&self, book: &Book) -> bool {
        book.metadata.book_id == self.book_id && book.root == self.book_root
    }
}

/// The open notebook with a provider the user picked (`None` when no book is open).
fn open_book_target_for_provider(state: &AppState, provider: &str) -> Option<CloudSyncPassTarget> {
    lock_book(&state.book)
        .as_ref()
        .map(|book| CloudSyncPassTarget {
            book_id: book.metadata.book_id.clone(),
            book_root: book.root.clone(),
            provider: provider.to_string(),
        })
}

/// The open notebook and its active cloud provider, read under the same lock (`None` when no book
/// is open or it has no active provider).
pub(super) fn open_book_target_for_active_provider(
    state: &AppState,
) -> Result<Option<CloudSyncPassTarget>, String> {
    let guard = lock_book(&state.book);
    let Some(book) = guard.as_ref() else {
        return Ok(None);
    };
    Ok(
        active_cloud_provider_for_book_root(&book.root)?.map(|provider| CloudSyncPassTarget {
            book_id: book.metadata.book_id.clone(),
            book_root: book.root.clone(),
            provider,
        }),
    )
}

/// Keeps the pending-refusal record in step with a finished pass for `provider` and `book_id`:
/// a success settles any earlier refusal; a refusal becomes the pending one. Returns whether a
/// refusal is new (differs from the one recorded), which only background passes act on.
pub(super) fn note_pass_outcome_for_pending_refusals<T>(
    state: &AppState,
    provider: &str,
    book_id: &str,
    result: &Result<T, SyncPassFailure>,
) -> bool {
    let pending = &state.pending_mass_deletion_refusals;
    match result {
        Ok(_) => {
            pending.clear(provider, book_id);
            false
        }
        Err(SyncPassFailure::MassDeletionRefused(refusal)) => {
            pending.record_and_report_if_new(refusal)
        }
        Err(SyncPassFailure::Message(_)) => false,
    }
}

/// `deletion_override` is the user's answer to an earlier mass-deletion refusal for this provider.
#[tauri::command]
pub fn sync_managed_cloud_now(
    app: AppHandle,
    provider: String,
    deletion_override: DeletionOverride,
) {
    // Run off the IPC worker so a slow network (or waiting for an in-flight pass) never ties it up;
    // the book lock is released during I/O (see `upload_book_to_cloud_inner`), so the UI stays
    // responsive. Report back via an event instead of a return value.
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let target = open_book_target_for_provider(&state, &provider);
        let result = match &target {
            None => Err(SyncPassFailure::from("no book is open".to_string())),
            Some(target) => upload_book_to_cloud_inner(
                &state,
                target,
                SyncPassTrigger::UserInitiated,
                deletion_override,
            )
            .and_then(|pass| {
                notify_git_exclusion_refresh_failure_of_pass(&app, &pass);
                mark_cloud_sync_provider_connected(&app, &provider, true)?;
                // The synced book, even if the user has since opened another.
                save_active_cloud_provider_for_book_root(&target.book_root, Some(&provider))?;
                Ok(pass.report)
            }),
        };
        // The user asked, so a refusal is always shown; recording it keeps the background loop
        // from re-showing the same one if the user dismisses it, and keeps it pending in Settings.
        if let Some(target) = &target {
            note_pass_outcome_for_pending_refusals(&state, &provider, &target.book_id, &result);
        }
        // A rejected grant found during the pass must outlive the process.
        persist_recorded_needs_reconnect_flags(&app, &state);
        emit_cloud_sync_finished(
            &app,
            CloudSyncFinished::from_pass_result(
                &provider,
                target.map(|target| target.book_id),
                result,
            ),
        );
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
    let Some(target) = open_book_target_for_active_provider(state)? else {
        return Ok(());
    };
    let connected_provider_ids = load_cloud_sync_connection_markers(app)?;
    if !connected_provider_ids.contains(&target.provider) {
        return Ok(());
    }
    let result = upload_book_to_cloud_inner(
        state,
        &target,
        SyncPassTrigger::Background,
        DeletionOverride::None,
    );
    let CloudSyncPassTarget {
        book_id, provider, ..
    } = target;
    let refusal_is_new =
        note_pass_outcome_for_pending_refusals(state, &provider, &book_id, &result);
    persist_recorded_needs_reconnect_flags(app, state);
    match result {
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
        // No planned action was applied, and the user must answer before this provider syncs
        // again, so the UI is told even though nobody pressed "Sync now" — once per distinct
        // refusal, not every interval.
        Err(SyncPassFailure::MassDeletionRefused(refusal)) => {
            tracing::warn!(provider = %provider, %refusal, refusal_is_new, "cloud auto-sync refused a mass deletion");
            if refusal_is_new {
                emit_cloud_sync_finished(
                    app,
                    CloudSyncFinished::from_pass_result(
                        &provider,
                        Some(book_id),
                        Err(SyncPassFailure::MassDeletionRefused(refusal)),
                    ),
                );
            }
        }
        Err(SyncPassFailure::Message(error)) if is_routine_sync_pass_skip(&error) => {}
        Err(SyncPassFailure::Message(error)) => {
            notify_reconnect_needed_after_failed_pass(app, state, &provider);
            return Err(format!("{provider}: {error}"));
        }
    }
    Ok(())
}

/// Deferred paths are retried by the next pass; a fragment that stays unreadable makes every pass
/// download the files it would have priced, so both are worth a log line.
fn log_paths_needing_another_pass(provider: &str, report: &SyncReport) {
    for deferred in &report.deferred {
        tracing::info!(
            provider,
            path = %syllepsis_core::log_redaction::loggable(&deferred.path),
            reason = ?deferred.reason,
            "cloud sync left a path for the next pass"
        );
    }
    for path in &report.persistently_deferred {
        tracing::warn!(
            provider,
            path = %syllepsis_core::log_redaction::loggable(path),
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

/// A pass was asked for one notebook but another is open now; it is not run.
pub(super) const OPEN_BOOK_CHANGED_BEFORE_SYNC_ERROR: &str =
    "the open notebook changed before sync started";

/// A background pass was planned for the book's active provider, which changed before it ran.
pub(super) const ACTIVE_PROVIDER_CHANGED_BEFORE_SYNC_ERROR: &str =
    "the notebook's sync provider changed before sync started";

/// One human-readable cloud pass for `target`, whose book must still be the open one (the book
/// the caller will report the outcome for) and, for a background pass, whose provider must still
/// be its active one. The legacy managed engine never runs here (it has its own deletion rules),
/// so `deletion_override` applies to the folder-style engine only.
///
/// A pass that failed for any reason but a routine skip or a refusal gets its native Drive token
/// checked (still under `sync_lock`), so a token Google rejected is replaced or flagged before
/// the caller persists needs_reconnect and decides on the notice.
pub(super) fn upload_book_to_cloud_inner(
    state: &AppState,
    target: &CloudSyncPassTarget,
    trigger: SyncPassTrigger,
    deletion_override: DeletionOverride,
) -> Result<CompletedCloudSyncPass, SyncPassFailure> {
    let result = run_cloud_sync_pass(state, target, trigger, deletion_override);
    if let Err(SyncPassFailure::Message(error)) = &result {
        if !is_routine_sync_pass_skip(error) {
            recover_native_google_drive_token_after_failed_operation(state, &target.provider);
        }
    }
    result
}

/// Failures that mean the pass did not run (or ran nothing) for an ordinary reason, not an error.
pub(super) fn is_routine_sync_pass_skip(error: &str) -> bool {
    error == "no book is open"
        || error == "sync is disabled"
        || error == SYNC_ALREADY_RUNNING_ERROR
        || error == OPEN_BOOK_CHANGED_BEFORE_SYNC_ERROR
        || error == ACTIVE_PROVIDER_CHANGED_BEFORE_SYNC_ERROR
}

fn run_cloud_sync_pass(
    state: &AppState,
    target: &CloudSyncPassTarget,
    trigger: SyncPassTrigger,
    deletion_override: DeletionOverride,
) -> Result<CompletedCloudSyncPass, SyncPassFailure> {
    let provider = target.provider.as_str();
    // A dedicated lock no UI command contends on; taken before the book mutex (see `sync_lock`).
    let _sync_guard = match trigger {
        SyncPassTrigger::UserInitiated => acquire_sync_lock_for_user_initiated_sync(state)?,
        SyncPassTrigger::Background => acquire_sync_lock_for_background_sync(state)?,
    };

    // Briefly lock the book only to snapshot what the engine needs (it operates on files, not the
    // `Book`), then drop the guard: credential refresh (network) and keychain reads below must not
    // stall every book command.
    let (root, book_name, book_id, sync_cfg, actor, author) = {
        let guard = lock_book(&state.book);
        let book = guard
            .as_ref()
            .ok_or_else(|| "no book is open".to_string())?;
        if !target.is_book(book) {
            return Err(OPEN_BOOK_CHANGED_BEFORE_SYNC_ERROR.to_string().into());
        }
        if trigger == SyncPassTrigger::Background
            && active_cloud_provider_for_book_root(&book.root)?.as_deref() != Some(provider)
        {
            return Err(ACTIVE_PROVIDER_CHANGED_BEFORE_SYNC_ERROR.to_string().into());
        }
        if !book.config.sync.enabled {
            return Err("sync is disabled".to_string().into());
        }
        let actor = syllepsis_core::sync::actor_id_for(&book.root).map_err(|e| e.to_string())?;
        let author = if book.config.sync.author.trim().is_empty() {
            actor.as_str().to_string()
        } else {
            book.config.sync.author.clone()
        };
        (
            book.root.clone(),
            book.metadata.name.clone(),
            book.metadata.book_id.clone(),
            book.config.sync.clone(),
            actor,
            author,
        )
    };
    let remote_root = resolved_cloud_book_sync_root(
        &CloudBookIdentity {
            book_root: &root,
            book_name: &book_name,
            book_id: &book_id,
        },
        provider,
        &opendal_store_for(state, provider)?,
    )?;
    let store = opendal_sync_provider_for(state, provider, &remote_root)?;

    verify_remote_book_identity(&store, &book_id)?;
    // Run the sync with NO book lock held — this is what keeps the UI responsive. Only each local
    // apply takes the book mutex (`BookMutexGate`), so a concurrent editor save is never
    // overwritten by bytes computed before it landed.
    let report = SyncEngine::new_human_readable_remote(
        root.clone(),
        Box::new(store),
        actor,
        &sync_cfg,
        book_id.clone(),
        author,
    )
    .with_local_apply_gate(Arc::new(BookMutexGate::new(Arc::clone(&state.book))))
    .with_deletion_override(deletion_override)
    .sync()?;
    log_paths_needing_another_pass(provider, &report);
    remember_cloud_remote_root_in_use(&root, provider, &remote_root);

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
        if target.is_book(book) {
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
            syllepsis_core::app::sync::remove_locked_note_text_after_sync_pass(book, &report);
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

/// Pins the folder this notebook's copy lives in, so a later rename keeps using it. Called once
/// the folder is in use: after a committed pass, or when the user explicitly picked it when opening
/// the notebook (even with sync turned off, so turning it on syncs with the picked folder). A
/// failure is logged, not returned: the work it follows has committed, and the next pass resolves
/// the same folder by its `_book.md` (step 2 of `resolved_cloud_book_sync_root`) and saves it then.
pub(super) fn remember_cloud_remote_root_in_use(
    book_root: &Path,
    provider: &str,
    remote_root: &str,
) {
    if let Err(error) =
        syllepsis_core::sync::save_cloud_remote_root(book_root, provider, remote_root)
    {
        tracing::warn!(provider, %error, "saving the cloud folder of a notebook failed");
    }
}
