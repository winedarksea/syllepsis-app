//! Commands for opening and creating books, and fetching the version string.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

use syllepsis_core::storage::{layout, Book, BookMetadata};

use crate::book_lock::{lock_book, run_on_worker};
use crate::state::{models_root_from_app_data, AppState, CacheScope};

/// Lightweight summary of the currently-open book sent to the UI on open/create.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BookInfo {
    pub name: String,
    pub path: String,
    /// `_book.md`'s `book_id`: sync events name the book they ran for by it.
    pub book_id: String,
    pub open_warning: Option<BookOpenWarningInfo>,
    /// Something the open-time sync could not resolve and the user must act on (e.g. two
    /// different book PINs), shown once after opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_notice: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TrackedBookInfo {
    pub name: String,
    pub path: String,
    pub available: bool,
    pub status: Option<String>,
    pub git: TrackedBookGitInfo,
    pub cloud: TrackedBookCloudInfo,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TrackedBookGitInfo {
    pub is_repository: bool,
    pub branch: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TrackedBookCloudInfo {
    pub active_provider: Option<String>,
    pub active_provider_display_name: Option<String>,
    pub known_provider_ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BookOpenWarningInfo {
    pub missing_reserved_files: Vec<String>,
    pub should_offer_create_here: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct TrackedBookPaths {
    paths: Vec<String>,
}

/// Serializes [`open_book`]. As a sync command it ran one at a time on the main thread; on a
/// worker, two quick opens could otherwise interleave and run open-time maintenance on the
/// wrong book.
static BOOK_OPEN_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Open an existing Syllepsis book at `path`. Runs on a worker: the index build and open-time
/// purges took 10 s on a low-end phone, all of it a frozen UI on the main thread.
#[tauri::command]
pub async fn open_book(app_handle: AppHandle, path: String) -> Result<BookInfo, String> {
    run_on_worker(app_handle, move |app, state| {
        let _serial = BOOK_OPEN_SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        open_book_now(app, state, path)
    })
    .await
}

fn open_book_now(app: &AppHandle, state: &AppState, path: String) -> Result<BookInfo, String> {
    let book_path = PathBuf::from(&path);
    let models_root = models_root(app)?;
    let book = Book::open(&book_path)
        .map(|book| book.with_models_root(models_root.clone()))
        .map_err(|e| e.to_string())?;
    let info = BookInfo {
        name: book.metadata.name.clone(),
        path: book_path.display().to_string(),
        book_id: book.metadata.book_id.clone(),
        open_warning: book
            .open_warning
            .as_ref()
            .map(|warning| BookOpenWarningInfo {
                missing_reserved_files: warning.missing_reserved_files.clone(),
                should_offer_create_here: warning.should_offer_create_here(),
            }),
        sync_notice: None,
    };
    track_book_path(app, &book_path)?;
    state
        .note_open_history
        .set_open_book(&book.metadata.book_id);
    *lock_book(&state.book) = Some(book);
    state.pin_session.lock().unwrap().lock();
    state.invalidate_llm_service();
    state.invalidate_derived_caches(CacheScope::All);
    if let Some(book) = lock_book(&state.book).as_ref() {
        if let Err(error) = syllepsis_core::app::lifecycle::purge_expired_now(book) {
            tracing::warn!(error = %error, "expired trash purge on open failed");
        }
        // Clears index rows left from before lock/exclude purged them eagerly.
        if let Err(error) = syllepsis_core::app::search::prune_unsearchable_index_rows(book) {
            tracing::warn!(error = %error, "search index prune on open failed");
        }
        if let Err(error) = syllepsis_core::app::image_assets::cleanup_stale_imports(book) {
            tracing::warn!(error = %error, "stale image import cleanup on open failed");
        }
    }
    super::book_open_maintenance::spawn_deferred_open_maintenance(
        app,
        book_path.clone(),
        models_root,
    );
    crate::book_watcher::start_for_open_book_or_log(app);
    Ok(info)
}

/// Create a new Syllepsis book as a subfolder of `parent_path`.
#[tauri::command]
pub fn create_book_in_parent(
    app: AppHandle,
    state: State<AppState>,
    parent_path: String,
    name: String,
    language: Option<String>,
    location: Option<String>,
) -> Result<BookInfo, String> {
    let parent_path = PathBuf::from(&parent_path);
    let metadata = metadata_from_create_details(name, language, location)?;
    let book_path = parent_path.join(folder_name_for_book(&metadata.name));
    let models_root = models_root(&app)?;
    let book = Book::create_with_metadata(&book_path, metadata)
        .map(|book| book.with_models_root(models_root))
        .map_err(|e| e.to_string())?;
    let info = book_info(&book_path, &book);
    track_book_path(&app, &book_path)?;
    state
        .note_open_history
        .set_open_book(&book.metadata.book_id);
    *lock_book(&state.book) = Some(book);
    state.pin_session.lock().unwrap().lock();
    state.invalidate_llm_service();
    state.invalidate_derived_caches(CacheScope::All);
    if let Some(book) = lock_book(&state.book).as_ref() {
        if let Err(error) = state.local_ai.enqueue_all_stale(book, true) {
            tracing::warn!(error = %error, "embedding enqueue for new book failed");
        }
    }
    crate::book_watcher::start_for_open_book_or_log(&app);
    Ok(info)
}

/// Books this device has successfully opened, created, or imported.
#[tauri::command]
pub async fn list_tracked_books(app_handle: AppHandle) -> Result<Vec<TrackedBookInfo>, String> {
    run_on_worker(app_handle, move |app, _state| {
        let app_data_dir = app
            .path()
            .app_data_dir()
            .map_err(|e| format!("resolve app data dir: {e}"))?;
        list_tracked_books_from_app_data(&app_data_dir)
    })
    .await
}

/// Remove a book from the launcher's tracked list without touching files on disk.
#[tauri::command]
pub fn forget_tracked_book(app: AppHandle, path: String) -> Result<(), String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    forget_tracked_book_from_app_data(&app_data_dir, Path::new(&path))
}

/// App version and build date for the Settings → About panel. The build date is baked in by
/// `build.rs` via the `SYLLEPSIS_BUILD_DATE` env var.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BuildInfo {
    pub version: String,
    pub build_date: String,
}

/// Return the app version and the date this binary was built.
#[tauri::command]
pub fn get_build_info() -> BuildInfo {
    BuildInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        build_date: env!("SYLLEPSIS_BUILD_DATE").to_string(),
    }
}

fn book_info(book_path: &Path, book: &Book) -> BookInfo {
    BookInfo {
        name: book.metadata.name.clone(),
        path: book_path.display().to_string(),
        book_id: book.metadata.book_id.clone(),
        open_warning: book
            .open_warning
            .as_ref()
            .map(|warning| BookOpenWarningInfo {
                missing_reserved_files: warning.missing_reserved_files.clone(),
                should_offer_create_here: warning.should_offer_create_here(),
            }),
        sync_notice: None,
    }
}

fn metadata_from_create_details(
    name: String,
    language: Option<String>,
    location: Option<String>,
) -> Result<BookMetadata, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("book name is required".to_string());
    }

    let mut metadata = BookMetadata::new(name);
    if let Some(language) = trimmed_non_empty(language) {
        metadata.language = language;
    }
    metadata.location = trimmed_non_empty(location);
    Ok(metadata)
}

fn trimmed_non_empty(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
}

pub(crate) fn folder_name_for_book(name: &str) -> String {
    let mut folder = String::new();
    let mut previous_was_separator = false;

    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            folder.push(character.to_ascii_lowercase());
            previous_was_separator = false;
        } else if !previous_was_separator {
            folder.push('-');
            previous_was_separator = true;
        }
    }

    let folder = folder.trim_matches('-');
    if folder.is_empty() {
        "untitled-book".to_string()
    } else {
        folder.to_string()
    }
}

fn models_root(app: &AppHandle) -> Result<PathBuf, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    Ok(models_root_from_app_data(&app_data_dir))
}

pub(crate) fn track_book_path(app: &AppHandle, path: &Path) -> Result<(), String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))?;
    track_book_path_in_app_data(&app_data_dir, path)
}

fn list_tracked_books_from_app_data(app_data_dir: &Path) -> Result<Vec<TrackedBookInfo>, String> {
    let tracked = load_tracked_book_paths(app_data_dir)?;
    Ok(tracked
        .paths
        .into_iter()
        .map(|path| tracked_book_info(Path::new(&path)))
        .collect())
}

fn forget_tracked_book_from_app_data(app_data_dir: &Path, path: &Path) -> Result<(), String> {
    let mut tracked = load_tracked_book_paths(app_data_dir)?;
    let normalized_path = normalized_book_path(path);
    tracked
        .paths
        .retain(|tracked_path| tracked_path != &normalized_path);
    save_tracked_book_paths(app_data_dir, &tracked)
}

fn track_book_path_in_app_data(app_data_dir: &Path, path: &Path) -> Result<(), String> {
    let mut tracked = load_tracked_book_paths(app_data_dir)?;
    let normalized_path = normalized_book_path(path);
    tracked
        .paths
        .retain(|tracked_path| tracked_path != &normalized_path);
    tracked.paths.insert(0, normalized_path);
    save_tracked_book_paths(app_data_dir, &tracked)
}

fn tracked_book_info(path: &Path) -> TrackedBookInfo {
    let path_string = path.display().to_string();
    let git = tracked_book_git_info(path);
    let cloud = tracked_book_cloud_info(path);
    if !path.exists() {
        return TrackedBookInfo {
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Missing Book")
                .to_string(),
            path: path_string,
            available: false,
            status: Some("not found on disk".to_string()),
            git,
            cloud,
        };
    }

    if !path.is_dir() {
        return TrackedBookInfo {
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Unavailable Book")
                .to_string(),
            path: path_string,
            available: false,
            status: Some("path is not a folder".to_string()),
            git,
            cloud,
        };
    }

    match Book::inspect(path) {
        Ok(book) => TrackedBookInfo {
            name: book.name,
            path: path_string,
            available: true,
            status: book
                .open_warning
                .map(|warning| format!("missing {}", warning.missing_reserved_files.join(", "))),
            git,
            cloud,
        },
        Err(error) => TrackedBookInfo {
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Unavailable Book")
                .to_string(),
            path: path_string,
            available: false,
            status: Some(error.to_string()),
            git,
            cloud,
        },
    }
}

fn tracked_book_git_info(path: &Path) -> TrackedBookGitInfo {
    let git_dir = path.join(".git");
    if !git_dir.exists() {
        return TrackedBookGitInfo::default();
    }
    TrackedBookGitInfo {
        is_repository: true,
        branch: read_git_branch(path),
    }
}

fn read_git_branch(path: &Path) -> Option<String> {
    let head = std::fs::read_to_string(path.join(".git").join("HEAD")).ok()?;
    let trimmed = head.trim();
    trimmed
        .strip_prefix("ref: refs/heads/")
        .map(str::to_string)
        .or_else(|| (!trimmed.is_empty()).then(|| trimmed.chars().take(12).collect()))
}

fn tracked_book_cloud_info(path: &Path) -> TrackedBookCloudInfo {
    let active_provider = read_active_cloud_provider(path);
    let mut known_provider_ids = known_cloud_provider_ids(path);
    if let Some(provider) = active_provider.as_ref() {
        if !known_provider_ids.contains(provider) {
            known_provider_ids.push(provider.clone());
        }
    }
    known_provider_ids.sort();
    known_provider_ids.dedup();
    TrackedBookCloudInfo {
        active_provider_display_name: active_provider.as_deref().map(cloud_provider_display_name),
        active_provider,
        known_provider_ids,
    }
}

/// Display only: an unreadable marker shows as "no active provider".
fn read_active_cloud_provider(path: &Path) -> Option<String> {
    syllepsis_core::sync::load_cloud_provider_marker(path)
        .ok()
        .flatten()
        .and_then(|marker| marker.provider)
}

fn known_cloud_provider_ids(path: &Path) -> Vec<String> {
    std::fs::read_dir(layout::sync_dir(path))
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|name| cloud_provider_id_from_sync_filename(&name))
        .collect()
}

fn cloud_provider_id_from_sync_filename(name: &str) -> Option<String> {
    if let Some(provider) = name
        .strip_prefix("state-")
        .and_then(|value| value.strip_suffix(".json"))
    {
        return Some(provider.to_string());
    }
    name.strip_prefix("managed-cloud-")
        .and_then(|value| value.strip_suffix(".json"))
        .map(str::to_string)
}

fn cloud_provider_display_name(provider: &str) -> String {
    match provider {
        "google_drive" => "Google Drive".to_string(),
        "dropbox" => "Dropbox".to_string(),
        "onedrive" => "OneDrive".to_string(),
        other => other.to_string(),
    }
}

fn load_tracked_book_paths(app_data_dir: &Path) -> Result<TrackedBookPaths, String> {
    let path = tracked_books_path(app_data_dir);
    if !path.exists() {
        return Ok(TrackedBookPaths::default());
    }
    let content = std::fs::read_to_string(&path)
        .map_err(|e| format!("read tracked books {}: {e}", path.display()))?;
    serde_json::from_str(&content)
        .map_err(|e| format!("parse tracked books {}: {e}", path.display()))
}

fn save_tracked_book_paths(app_data_dir: &Path, tracked: &TrackedBookPaths) -> Result<(), String> {
    std::fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("create app data dir {}: {e}", app_data_dir.display()))?;
    let path = tracked_books_path(app_data_dir);
    let content = serde_json::to_string_pretty(tracked).map_err(|e| e.to_string())?;
    std::fs::write(&path, content)
        .map_err(|e| format!("write tracked books {}: {e}", path.display()))
}

fn tracked_books_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("tracked-books.json")
}

fn normalized_book_path(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_name_for_book_is_filesystem_friendly() {
        assert_eq!(folder_name_for_book("My Field Notes"), "my-field-notes");
        assert_eq!(folder_name_for_book("  Notes: 2026! "), "notes-2026");
        assert_eq!(folder_name_for_book("..."), "untitled-book");
    }

    #[test]
    fn metadata_from_create_details_trims_optional_fields() {
        let metadata = metadata_from_create_details(
            " Field Notes ".to_string(),
            Some(" es ".to_string()),
            Some(" Chicago ".to_string()),
        )
        .unwrap();

        assert_eq!(metadata.name, "Field Notes");
        assert_eq!(metadata.language, "es");
        assert_eq!(metadata.location.as_deref(), Some("Chicago"));
    }

    #[test]
    fn tracked_book_persistence_deduplicates_paths() {
        let app_data_dir = tempfile::tempdir().unwrap();
        let book_dir = tempfile::tempdir().unwrap();

        track_book_path_in_app_data(app_data_dir.path(), book_dir.path()).unwrap();
        track_book_path_in_app_data(app_data_dir.path(), book_dir.path()).unwrap();

        let tracked = load_tracked_book_paths(app_data_dir.path()).unwrap();
        assert_eq!(tracked.paths.len(), 1);
        assert_eq!(tracked.paths[0], normalized_book_path(book_dir.path()));
    }

    #[test]
    fn list_tracked_books_returns_existing_book_names() {
        let app_data_dir = tempfile::tempdir().unwrap();
        let parent_dir = tempfile::tempdir().unwrap();
        let book_root = parent_dir.path().join("field-book");
        Book::create(&book_root, "Field Book").unwrap();

        track_book_path_in_app_data(app_data_dir.path(), &book_root).unwrap();

        let books = list_tracked_books_from_app_data(app_data_dir.path()).unwrap();
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].name, "Field Book");
        assert!(books[0].available);
    }

    #[test]
    fn list_tracked_books_marks_missing_paths_unavailable() {
        let app_data_dir = tempfile::tempdir().unwrap();
        let missing_path = app_data_dir.path().join("missing-book");

        track_book_path_in_app_data(app_data_dir.path(), &missing_path).unwrap();

        let books = list_tracked_books_from_app_data(app_data_dir.path()).unwrap();
        assert_eq!(books.len(), 1);
        assert!(!books[0].available);
        assert_eq!(books[0].status.as_deref(), Some("not found on disk"));
    }

    #[test]
    fn list_tracked_books_keeps_recent_order_and_surfaces_reserved_file_problems() {
        let app_data = tempfile::tempdir().unwrap();
        let parent = tempfile::tempdir().unwrap();
        let missing_config = parent.path().join("missing-config");
        let malformed_config = parent.path().join("malformed-config");
        Book::create(&missing_config, "Missing Config").unwrap();
        Book::create(&malformed_config, "Malformed Config").unwrap();
        std::fs::remove_file(layout::config_path(&missing_config)).unwrap();
        std::fs::write(layout::config_path(&malformed_config), "broken: [").unwrap();
        track_book_path_in_app_data(app_data.path(), &missing_config).unwrap();
        track_book_path_in_app_data(app_data.path(), &malformed_config).unwrap();

        let books = list_tracked_books_from_app_data(app_data.path()).unwrap();
        assert_eq!(books.len(), 2);
        assert_eq!(books[0].path, normalized_book_path(&malformed_config));
        assert!(!books[0].available);
        assert_eq!(books[1].name, "Missing Config");
        assert!(books[1].available);
        assert_eq!(books[1].status.as_deref(), Some("missing _config.yaml"));
    }

    #[test]
    fn forget_tracked_book_removes_only_launcher_entry() {
        let app_data_dir = tempfile::tempdir().unwrap();
        let book_dir = tempfile::tempdir().unwrap();

        track_book_path_in_app_data(app_data_dir.path(), book_dir.path()).unwrap();
        forget_tracked_book_from_app_data(app_data_dir.path(), book_dir.path()).unwrap();

        let tracked = load_tracked_book_paths(app_data_dir.path()).unwrap();
        assert!(tracked.paths.is_empty());
        assert!(book_dir.path().exists());
    }
}
