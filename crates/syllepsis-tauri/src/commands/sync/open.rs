//! Listing cloud notebooks and downloading/opening one locally.

use super::*;
use crate::book_lock::{lock_book, run_on_worker};
use crate::book_mutex_gate::BookMutexGate;
use syllepsis_core::sync::{contained_join, LocalApplyGate, ManagedObjectListDepth};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudBookSummary {
    pub book_id: String,
    pub name: String,
    pub updated_at: String,
    pub remote_root: String,
    pub layout: String,
}

/// A `_book.md` or `manifest.json` that could not be read or parsed. Reported instead of
/// failing the whole listing, so one bad folder never hides every other notebook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct UnreadableCloudBookEntry {
    pub remote_path: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CloudBookListing {
    pub books: Vec<CloudBookSummary>,
    pub unreadable_entries: Vec<UnreadableCloudBookEntry>,
}

/// On a worker: resolving credentials may refresh over the network, and on Android it may call
/// Play Services, which deadlocks if called from the main thread sync commands run on.
#[tauri::command]
pub async fn list_cloud_books(
    app_handle: AppHandle,
    provider: String,
) -> Result<CloudBookListing, String> {
    run_on_worker(app_handle, move |_, state| {
        let result = opendal_store_for(state, &provider)
            .and_then(|store| list_cloud_books_from_store(&store));
        checking_native_drive_token_on_failure(state, &provider, result)
    })
    .await
}

pub(super) fn list_cloud_books_from_store<S: ManagedObjectStore>(
    store: &S,
) -> Result<CloudBookListing, String> {
    let mut listing = CloudBookListing::default();
    collect_human_readable_cloud_book_summaries(store, &mut listing)?;
    collect_legacy_managed_cloud_book_summaries(store, &mut listing)?;
    listing.books.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.remote_root.cmp(&b.remote_root))
    });
    listing
        .books
        .dedup_by(|a, b| a.book_id == b.book_id && a.layout == b.layout);
    Ok(listing)
}

fn collect_human_readable_cloud_book_summaries<S: ManagedObjectStore>(
    store: &S,
    listing: &mut CloudBookListing,
) -> Result<(), String> {
    let entries = store
        .list(HUMAN_READABLE_CLOUD_ROOT, ManagedObjectListDepth::Recursive)
        .map_err(|e| e.to_string())?;
    for entry in entries {
        let Some(remote_root) = entry.path.strip_suffix(HUMAN_READABLE_BOOK_META_SUFFIX) else {
            continue;
        };
        let metadata = store
            .get(&entry.path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| book_metadata_from_markdown_bytes(&bytes));
        match metadata {
            Ok(metadata) => listing.books.push(CloudBookSummary {
                book_id: metadata.book_id,
                name: metadata.name,
                updated_at: Utc::now().to_rfc3339(),
                remote_root: remote_root.to_string(),
                layout: CLOUD_BOOK_LAYOUT_HUMAN_READABLE.to_string(),
            }),
            Err(error) => listing.unreadable_entries.push(UnreadableCloudBookEntry {
                remote_path: entry.path.clone(),
                error,
            }),
        }
    }
    Ok(())
}

fn collect_legacy_managed_cloud_book_summaries<S: ManagedObjectStore>(
    store: &S,
    listing: &mut CloudBookListing,
) -> Result<(), String> {
    let entries = store
        .list("syllepsis-sync/books/", ManagedObjectListDepth::Recursive)
        .map_err(|e| e.to_string())?;
    for entry in entries {
        let Some(remote_root) = entry.path.strip_suffix("manifest.json") else {
            continue;
        };
        let manifest = store
            .get(&entry.path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                serde_json::from_slice::<syllepsis_core::sync::BookManifest>(&bytes)
                    .map_err(|e| format!("parse cloud manifest.json: {e}"))
            });
        match manifest {
            Ok(manifest) => listing.books.push(CloudBookSummary {
                book_id: manifest.book_id,
                name: manifest.name,
                updated_at: manifest.updated_at.to_rfc3339(),
                remote_root: remote_root.to_string(),
                layout: CLOUD_BOOK_LAYOUT_LEGACY_MANAGED.to_string(),
            }),
            Err(error) => listing.unreadable_entries.push(UnreadableCloudBookEntry {
                remote_path: entry.path.clone(),
                error,
            }),
        }
    }
    Ok(())
}

pub(super) fn book_metadata_from_markdown_bytes(bytes: &[u8]) -> Result<BookMetadata, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| format!("parse _book.md utf-8: {error}"))?;
    let (frontmatter, _) = split_frontmatter(text)
        .ok_or_else(|| "cloud _book.md is missing frontmatter".to_string())?;
    serde_yaml::from_str(&frontmatter).map_err(|error| format!("parse cloud _book.md: {error}"))
}

/// On a worker for the same reason as [`list_cloud_books`].
#[tauri::command]
pub async fn open_cloud_book(
    app_handle: AppHandle,
    provider: String,
    book_id: String,
    remote_root: String,
    layout: String,
    parent_path: String,
) -> Result<crate::commands::book::BookInfo, String> {
    run_on_worker(app_handle, move |app, state| {
        // Held through the book swap: open-time engine runs are sync passes like any other, and a
        // background pass must not interleave with them or with replacing the open book.
        let _sync_guard = acquire_sync_lock_for_user_initiated_sync(state)?;
        let open_book = match layout.as_str() {
            CLOUD_BOOK_LAYOUT_HUMAN_READABLE => open_human_readable_cloud_book,
            CLOUD_BOOK_LAYOUT_LEGACY_MANAGED => open_legacy_managed_cloud_book,
            other => return Err(format!("unknown cloud book layout: {other}")),
        };
        let result = opendal_store_for(state, &provider).and_then(|store| {
            open_book(
                app,
                state,
                &provider,
                &book_id,
                &remote_root,
                &parent_path,
                store,
            )
        });
        checking_native_drive_token_on_failure(state, &provider, result)
    })
    .await
}

/// Whether opening ran the sync engine against an existing local copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OpenTimeSyncOutcome {
    /// The pass committed. A failed git-exclusion refresh after it is a message for the user,
    /// never a failed open: failing would block opening the notebook until `.gitignore` is fixed.
    Synced {
        git_exclusion_refresh_failure: Option<String>,
    },
    SkippedBecauseSyncDisabled,
}

/// Runs the human-readable engine for an already-downloaded notebook, unless the user turned
/// sync off for it. `connect_remote` is only called when syncing, so a disabled notebook makes
/// no network calls at all.
///
/// `local_apply_gate` serialises the pass's local writes with other writers of the same folder:
/// the folder being opened may already be the open book, whose editor saves run under the book
/// mutex.
pub(super) fn sync_existing_local_book_on_open(
    book: &Book,
    local_apply_gate: Arc<dyn LocalApplyGate>,
    connect_remote: impl FnOnce() -> Result<Box<dyn SyncProvider>, String>,
) -> Result<OpenTimeSyncOutcome, String> {
    if !book.config.sync.enabled {
        return Ok(OpenTimeSyncOutcome::SkippedBecauseSyncDisabled);
    }
    let remote = connect_remote()?;
    let actor = syllepsis_core::sync::actor_id_for(&book.root).map_err(|e| e.to_string())?;
    let author = if book.config.sync.author.trim().is_empty() {
        actor.as_str().to_string()
    } else {
        book.config.sync.author.clone()
    };
    let report = SyncEngine::new_human_readable_remote(
        book.root.clone(),
        remote,
        actor,
        &book.config.sync,
        book.metadata.book_id.clone(),
        author,
    )
    .with_local_apply_gate(Arc::clone(&local_apply_gate))
    .sync()
    .map_err(|e| e.to_string())?;
    // The withheld set is read from the in-memory index, which predates the pass, so it is re-read
    // first. `book` is a separate instance, but its folder may be the open book's: run through the
    // gate (the book mutex in the app) so the `.gitignore`/git-index rewrite cannot interleave
    // with an editor save changing that book's withheld set.
    let mut git_exclusion_refresh_failure = None;
    local_apply_gate
        .run(&mut || {
            git_exclusion_refresh_failure =
                crate::commands::publish::refresh_index_then_git_exclusion_after_committed_writes(
                    book,
                    OPEN_TIME_SYNC_COMPLETED_CHANGE,
                );
            syllepsis_core::app::sync::scrub_pack_history_after_sync_pass(book, &report);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
    Ok(OpenTimeSyncOutcome::Synced {
        git_exclusion_refresh_failure,
    })
}

const OPEN_TIME_SYNC_COMPLETED_CHANGE: &str = "notebook synced";

fn open_human_readable_cloud_book(
    app: &AppHandle,
    state: &AppState,
    provider: &str,
    book_id: &str,
    remote_root: &str,
    parent_path: &str,
    store: OpenDalManagedObjectStore,
) -> Result<crate::commands::book::BookInfo, String> {
    let meta_path = format!("{remote_root}{HUMAN_READABLE_BOOK_META_SUFFIX}");
    let metadata =
        book_metadata_from_markdown_bytes(&store.get(&meta_path).map_err(|e| e.to_string())?)?;
    if metadata.book_id != book_id {
        return Err("selected cloud notebook metadata did not match requested book id".to_string());
    }
    let root = local_cloud_book_root(Path::new(parent_path), &metadata)?;
    if root.exists() {
        let book = Book::open(&root).map_err(|e| e.to_string())?;
        if book.metadata.book_id != metadata.book_id {
            return Err(format!(
                "local folder {} already contains a different notebook",
                root.display()
            ));
        }
        // `open_cloud_book` holds only `sync_lock` here, never the book mutex, so the gate can take it.
        let gate = Arc::new(BookMutexGate::new(Arc::clone(&state.book)));
        let outcome = sync_existing_local_book_on_open(&book, gate, || {
            let op = opendal_operator_for(
                state,
                provider,
                &operator_root_from_remote_root(remote_root),
            )?;
            let sync_provider = OpenDalSyncProvider {
                provider: provider.to_string(),
                op,
            };
            Ok(Box::new(sync_provider) as Box<dyn SyncProvider>)
        })?;
        // Shown by the book picker as the open's sync notice (the workspace is not mounted yet).
        if let OpenTimeSyncOutcome::Synced {
            git_exclusion_refresh_failure: Some(message),
        } = outcome
        {
            tracing::warn!(error = %message, "git exclusion refresh after open-time sync failed");
            remember_cloud_remote_root_in_use(
                &root,
                provider,
                &operator_root_from_remote_root(remote_root),
            );
            return open_downloaded_cloud_book(app, state, root, provider, Some(message));
        }
    } else {
        download_human_readable_cloud_book(&store, remote_root, &root)?;
    }
    // The folder the user picked is this device's copy from now on, whatever the notebook's name:
    // saved after a committed open-time pass, after a download, and also when sync is turned off
    // for the notebook (no pass ran), since the pick itself is the user's explicit choice. A failed
    // pass returned above, so a refused pass never re-points the notebook.
    remember_cloud_remote_root_in_use(
        &root,
        provider,
        &operator_root_from_remote_root(remote_root),
    );
    open_downloaded_cloud_book(app, state, root, provider, None)
}

fn open_legacy_managed_cloud_book(
    app: &AppHandle,
    state: &AppState,
    provider: &str,
    book_id: &str,
    remote_root: &str,
    parent_path: &str,
    store: OpenDalManagedObjectStore,
) -> Result<crate::commands::book::BookInfo, String> {
    let manifest_path = format!("{remote_root}manifest.json");
    let manifest: syllepsis_core::sync::BookManifest =
        serde_json::from_slice(&store.get(&manifest_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if manifest.book_id != book_id {
        return Err("selected cloud notebook manifest did not match requested book id".to_string());
    }
    let metadata = BookMetadata {
        book_id: manifest.book_id.clone(),
        name: manifest.name.clone(),
        ..BookMetadata::new(&manifest.name)
    };
    let root = local_cloud_book_root(Path::new(parent_path), &metadata)?;
    let mut book = if root.exists() {
        let book = Book::open(&root).map_err(|e| e.to_string())?;
        if book.metadata.book_id != manifest.book_id {
            return Err(format!(
                "local folder {} already contains a different notebook",
                root.display()
            ));
        }
        book
    } else {
        Book::create(&root, &manifest.name).map_err(|e| e.to_string())?
    };
    book.metadata.book_id = manifest.book_id;
    book.save_metadata().map_err(|e| e.to_string())?;
    // A freshly created book has sync enabled by default, so this only skips an existing local
    // copy the user turned sync off for.
    let mut sync_notice = None;
    if book.config.sync.enabled {
        let mut engine = ManagedCloudSyncEngine::new(&book, store, provider);
        let report = engine.sync().map_err(|e| e.to_string())?;
        sync_notice = managed_sync_notice(&report);
    }
    open_downloaded_cloud_book(app, state, root, provider, sync_notice)
}

/// What the user must know after a managed-cloud sync, if anything.
fn managed_sync_notice(report: &syllepsis_core::sync::ManagedCloudReport) -> Option<String> {
    report.pinlock_keycheck_conflict.then(|| {
        "The PIN for this notebook was set or changed separately on this device and on another. \
         PIN-locked notes will not sync until both devices use the same PIN setup. Locked notes \
         on this device still open with this device's PIN."
            .to_string()
    })
}

fn open_downloaded_cloud_book(
    app: &AppHandle,
    state: &AppState,
    root: PathBuf,
    provider: &str,
    sync_notice: Option<String>,
) -> Result<crate::commands::book::BookInfo, String> {
    let models_root = app
        .path()
        .app_data_dir()
        .map(|app_data_dir| crate::state::models_root_from_app_data(&app_data_dir))
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    let book = Book::open(&root)
        .map(|book| book.with_models_root(models_root))
        .map_err(|e| e.to_string())?;
    let info = crate::commands::book::BookInfo {
        name: book.metadata.name.clone(),
        path: root.display().to_string(),
        book_id: book.metadata.book_id.clone(),
        open_warning: book.open_warning.as_ref().map(|warning| {
            crate::commands::book::BookOpenWarningInfo {
                missing_reserved_files: warning.missing_reserved_files.clone(),
                should_offer_create_here: warning.should_offer_create_here(),
            }
        }),
        sync_notice,
    };
    crate::commands::book::track_book_path(app, &root)?;
    save_active_cloud_provider_for_book_root(&root, Some(provider))?;
    *lock_book(&state.book) = Some(book);
    state.invalidate_llm_service();
    state.invalidate_derived_caches(crate::state::CacheScope::All);
    if let Some(book) = lock_book(&state.book).as_ref() {
        if let Err(error) = syllepsis_core::app::lifecycle::purge_expired_now(book) {
            tracing::warn!(error = %error, "expired trash purge on open failed");
        }
        // Clears index rows left from before lock/exclude purged them eagerly.
        if let Err(error) = syllepsis_core::app::search::prune_unsearchable_index_rows(book) {
            tracing::warn!(error = %error, "search index prune on open failed");
        }
        if let Err(error) = state.local_ai.enqueue_all_stale(book, false) {
            tracing::warn!(error = %error, "embedding enqueue on open failed");
        }
    }
    crate::book_watcher::start_for_open_book_or_log(app);
    Ok(info)
}

/// Every remote path is checked with `contained_join` before anything is written, so a hostile
/// or corrupt remote (`../x`, absolute paths, `a/../../b`) fails the download cleanly instead of
/// writing outside the notebook folder or leaving a half-downloaded one.
pub(super) fn download_human_readable_cloud_book<S: ManagedObjectStore>(
    store: &S,
    remote_root: &str,
    local_root: &Path,
) -> Result<(), String> {
    let entries = store
        .list(remote_root, ManagedObjectListDepth::Recursive)
        .map_err(|e| e.to_string())?;
    let mut downloads = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(relative) = entry.path.strip_prefix(remote_root) else {
            continue;
        };
        if relative.is_empty() {
            continue;
        }
        let destination = contained_join(local_root, relative).ok_or_else(|| {
            format!(
                "cloud notebook contains a path that would escape the local notebook folder: \
                 {:?}; download refused",
                entry.path
            )
        })?;
        downloads.push((entry.path, destination));
    }
    fs::create_dir_all(local_root).map_err(|error| {
        format!(
            "create local notebook folder {}: {error}",
            local_root.display()
        )
    })?;
    for (remote_path, destination) in downloads {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "create local cloud notebook directory {}: {error}",
                    parent.display()
                )
            })?;
        }
        let bytes = store.get(&remote_path).map_err(|e| e.to_string())?;
        fs::write(&destination, bytes).map_err(|error| {
            format!(
                "write local cloud notebook file {}: {error}",
                destination.display()
            )
        })?;
    }
    Ok(())
}

pub(super) fn local_cloud_book_root(
    parent_path: &Path,
    metadata: &BookMetadata,
) -> Result<PathBuf, String> {
    let preferred = parent_path.join(safe_book_folder_name(&metadata.name));
    if !preferred.exists() {
        return Ok(preferred);
    }
    if local_book_id(&preferred)?.as_deref() == Some(&metadata.book_id) {
        return Ok(preferred);
    }
    unique_cloud_book_root(parent_path, &metadata.name)
}

fn local_book_id(root: &Path) -> Result<Option<String>, String> {
    if !root.is_dir() {
        return Ok(None);
    }
    match Book::open(root) {
        Ok(book) => Ok(Some(book.metadata.book_id)),
        Err(_) => Ok(None),
    }
}

fn unique_cloud_book_root(parent_path: &Path, name: &str) -> Result<PathBuf, String> {
    let base = safe_book_folder_name(name);
    for index in 2..1000 {
        let candidate = parent_path.join(format!("{base}-{index}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(format!(
        "could not find an unused local folder for notebook {name:?} under {}",
        parent_path.display()
    ))
}
