//! Where books live on platforms without a folder picker.
//!
//! The dialog plugin has no folder picker on mobile (`FolderPickerNotImplemented`), so on
//! Android and iOS every wizard that asks "where should the book folder go?" uses this fixed,
//! app-private folder instead. App-private storage needs no permission, but the OS deletes it
//! when the app is uninstalled: the frontend says so, and sync is how a phone keeps a copy.

use std::path::{Path, PathBuf};

use tauri::AppHandle;
#[cfg(mobile)]
use tauri::Manager;

/// Subfolder of the app data dir holding one folder per book.
const PLATFORM_BOOKS_SUBFOLDER: &str = "books";

// Desktop builds never call it (the user picks a folder); its test runs everywhere.
#[cfg_attr(desktop, allow(dead_code))]
fn books_folder_under(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(PLATFORM_BOOKS_SUBFOLDER)
}

/// The folder new books are created in when the platform cannot pick one (created if missing),
/// or `None` on desktop, where the user chooses a folder.
#[tauri::command]
pub fn platform_books_folder(app: AppHandle) -> Result<Option<String>, String> {
    #[cfg(mobile)]
    {
        let app_data_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("resolve app data dir: {error}"))?;
        let folder = books_folder_under(&app_data_dir);
        std::fs::create_dir_all(&folder)
            .map_err(|error| format!("create books folder {}: {error}", folder.display()))?;
        Ok(Some(folder.to_string_lossy().into_owned()))
    }
    #[cfg(desktop)]
    {
        let _ = app;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn books_live_in_their_own_subfolder_of_the_app_data_dir() {
        let app_data_dir = Path::new("/data/user/0/com.syllepsis.app");
        assert_eq!(
            books_folder_under(app_data_dir),
            PathBuf::from("/data/user/0/com.syllepsis.app/books")
        );
    }
}
