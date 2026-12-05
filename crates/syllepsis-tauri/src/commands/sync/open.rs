//! Listing cloud notebooks and downloading/opening one locally.

use super::*;
use crate::book_lock::lock_book;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudBookSummary {
    pub book_id: String,
    pub name: String,
    pub updated_at: String,
    pub remote_root: String,
    pub layout: String,
}

#[tauri::command]
pub fn list_cloud_books(
    state: State<AppState>,
    provider: String,
) -> Result<Vec<CloudBookSummary>, String> {
    let store = opendal_store_for(&state, &provider)?;
    list_cloud_books_from_store(&store)
}

fn list_cloud_books_from_store(
    store: &OpenDalManagedObjectStore,
) -> Result<Vec<CloudBookSummary>, String> {
    let mut summaries = human_readable_cloud_book_summaries(store)?;
    summaries.extend(legacy_managed_cloud_book_summaries(store)?);
    summaries.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.remote_root.cmp(&b.remote_root))
    });
    summaries.dedup_by(|a, b| a.book_id == b.book_id && a.layout == b.layout);
    Ok(summaries)
}

fn human_readable_cloud_book_summaries(
    store: &OpenDalManagedObjectStore,
) -> Result<Vec<CloudBookSummary>, String> {
    let entries = store.list_recursive(HUMAN_READABLE_CLOUD_ROOT)?;
    let mut summaries = Vec::new();
    for entry in entries {
        if !entry.path.ends_with(HUMAN_READABLE_BOOK_META_SUFFIX) {
            continue;
        }
        let bytes = store.get(&entry.path).map_err(|e| e.to_string())?;
        let metadata = book_metadata_from_markdown_bytes(&bytes)?;
        let Some(remote_root) = entry.path.strip_suffix(HUMAN_READABLE_BOOK_META_SUFFIX) else {
            continue;
        };
        summaries.push(CloudBookSummary {
            book_id: metadata.book_id,
            name: metadata.name,
            updated_at: Utc::now().to_rfc3339(),
            remote_root: remote_root.to_string(),
            layout: CLOUD_BOOK_LAYOUT_HUMAN_READABLE.to_string(),
        });
    }
    Ok(summaries)
}

fn legacy_managed_cloud_book_summaries(
    store: &OpenDalManagedObjectStore,
) -> Result<Vec<CloudBookSummary>, String> {
    let entries = store.list_recursive("syllepsis-sync/books/")?;
    let mut summaries = Vec::new();
    for entry in entries {
        if !entry.path.ends_with("/manifest.json") && !entry.path.ends_with("manifest.json") {
            continue;
        }
        let bytes = store.get(&entry.path).map_err(|e| e.to_string())?;
        let manifest: syllepsis_core::sync::BookManifest =
            serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let Some(remote_root) = entry.path.strip_suffix("manifest.json") else {
            continue;
        };
        summaries.push(CloudBookSummary {
            book_id: manifest.book_id,
            name: manifest.name,
            updated_at: manifest.updated_at.to_rfc3339(),
            remote_root: remote_root.to_string(),
            layout: CLOUD_BOOK_LAYOUT_LEGACY_MANAGED.to_string(),
        });
    }
    Ok(summaries)
}

pub(super) fn book_metadata_from_markdown_bytes(bytes: &[u8]) -> Result<BookMetadata, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| format!("parse _book.md utf-8: {error}"))?;
    let (frontmatter, _) = split_frontmatter(text)
        .ok_or_else(|| "cloud _book.md is missing frontmatter".to_string())?;
    serde_yaml::from_str(&frontmatter).map_err(|error| format!("parse cloud _book.md: {error}"))
}

#[tauri::command]
pub fn open_cloud_book(
    app: AppHandle,
    state: State<AppState>,
    provider: String,
    book_id: String,
    remote_root: String,
    layout: String,
    parent_path: String,
) -> Result<crate::commands::book::BookInfo, String> {
    let store = opendal_store_for(&state, &provider)?;
    match layout.as_str() {
        CLOUD_BOOK_LAYOUT_HUMAN_READABLE => open_human_readable_cloud_book(
            &app,
            &state,
            &provider,
            &book_id,
            &remote_root,
            &parent_path,
            store,
        ),
        CLOUD_BOOK_LAYOUT_LEGACY_MANAGED => open_legacy_managed_cloud_book(
            &app,
            &state,
            &provider,
            &book_id,
            &remote_root,
            &parent_path,
            store,
        ),
        other => Err(format!("unknown cloud book layout: {other}")),
    }
}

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
        let op = opendal_operator_for(
            state,
            provider,
            &operator_root_from_remote_root(remote_root),
        )?;
        let sync_provider = OpenDalSyncProvider {
            provider: provider.to_string(),
            op,
        };
        let actor = syllepsis_core::sync::actor_id_for(&book.root).map_err(|e| e.to_string())?;
        let author = if book.config.sync.author.trim().is_empty() {
            actor.as_str().to_string()
        } else {
            book.config.sync.author.clone()
        };
        SyncEngine::new_human_readable_remote(
            book.root.clone(),
            Box::new(sync_provider),
            actor,
            &book.config.sync,
            book.metadata.book_id.clone(),
            author,
        )
        .sync()
        .map_err(|e| e.to_string())?;
    } else {
        download_human_readable_cloud_book(&store, remote_root, &root)?;
    }
    open_downloaded_cloud_book(app, state, root, provider)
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
    let mut engine = ManagedCloudSyncEngine::new(&book, store, provider);
    engine.sync().map_err(|e| e.to_string())?;
    open_downloaded_cloud_book(app, state, root, provider)
}

fn open_downloaded_cloud_book(
    app: &AppHandle,
    state: &AppState,
    root: PathBuf,
    provider: &str,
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
        open_warning: book.open_warning.as_ref().map(|warning| {
            crate::commands::book::BookOpenWarningInfo {
                missing_reserved_files: warning.missing_reserved_files.clone(),
                should_offer_create_here: warning.should_offer_create_here(),
            }
        }),
    };
    crate::commands::book::track_book_path(app, &root)?;
    save_active_cloud_provider_for_book_root(&root, Some(provider))?;
    *lock_book(&state.book) = Some(book);
    state.invalidate_llm_service();
    state.invalidate_graph_corpus();
    if let Some(book) = lock_book(&state.book).as_ref() {
        let _ = syllepsis_core::app::lifecycle::purge_expired_now(book);
        let _ = state.local_ai.enqueue_all_stale(book, false);
    }
    Ok(info)
}

fn download_human_readable_cloud_book(
    store: &OpenDalManagedObjectStore,
    remote_root: &str,
    local_root: &Path,
) -> Result<(), String> {
    let entries = store.list_recursive(remote_root)?;
    fs::create_dir_all(local_root).map_err(|error| {
        format!(
            "create local notebook folder {}: {error}",
            local_root.display()
        )
    })?;
    for entry in entries {
        let Some(rel) = entry.path.strip_prefix(remote_root) else {
            continue;
        };
        if rel.is_empty() {
            continue;
        }
        let destination = local_root.join(rel);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "create local cloud notebook directory {}: {error}",
                    parent.display()
                )
            })?;
        }
        let bytes = store.get(&entry.path).map_err(|e| e.to_string())?;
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
