//! Book document exports and the shared writer for save-dialog destinations.

use std::fs;

use tauri::{AppHandle, State};

use syllepsis_core::app::commands as app;

use crate::book_lock::with_book;
use crate::commands::picked_file_localizer::is_content_uri;
use crate::commands::plugins::PluginRuntime;
use crate::state::AppState;

/// Export the full book as HTML, using code-block renderer plugins where available.
#[tauri::command]
pub fn export_html(
    app_handle: AppHandle,
    state: State<AppState>,
    plugins: State<PluginRuntime>,
    path: String,
) -> Result<(), String> {
    let html = with_book!(state, book, {
        plugins.set_book_root(Some(book.root.clone()));
        app::export_html(book, &|lang, code| plugins.render_code_block(lang, code))
            .map_err(|e| e.to_string())
    })?;
    write_export(&app_handle, &path, html.as_bytes()).map_err(|e| format!("write HTML: {e}"))
}

/// Export the full book as Markdown.
#[tauri::command]
pub fn export_markdown_to_file(
    app_handle: AppHandle,
    state: State<AppState>,
    path: String,
) -> Result<(), String> {
    let markdown = with_book!(state, book, {
        app::export_markdown(book).map_err(|e| e.to_string())
    })?;
    write_export(&app_handle, &path, markdown.as_bytes())
        .map_err(|e| format!("write Markdown: {e}"))
}

pub(super) fn write_export(
    app_handle: &AppHandle,
    destination: &str,
    contents: &[u8],
) -> Result<(), String> {
    if is_content_uri(destination) {
        write_content_uri(app_handle, destination, contents)
    } else {
        fs::write(destination, contents).map_err(|error| error.to_string())
    }
}

#[cfg(target_os = "android")]
fn write_content_uri(
    app_handle: &AppHandle,
    destination: &str,
    contents: &[u8],
) -> Result<(), String> {
    use std::io::Write;

    use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

    use crate::commands::picked_file_localizer::refuse_own_app_content_uri;

    let uri =
        tauri::Url::parse(destination).map_err(|error| format!("invalid save URI: {error}"))?;
    // The document picker grants access to the chosen URI. Our own providers are accessible
    // without a grant, so refuse them before opening a writable descriptor.
    refuse_own_app_content_uri(uri.as_str(), &app_handle.config().identifier)?;
    let mut options = OpenOptions::new();
    options.write(true).truncate(true);
    let mut file = app_handle
        .fs()
        .open(FilePath::Url(uri), options)
        .map_err(|error| format!("open export destination: {error}"))?;
    file.write_all(contents).map_err(|error| error.to_string())
}

#[cfg(not(target_os = "android"))]
fn write_content_uri(
    _app_handle: &AppHandle,
    _destination: &str,
    _contents: &[u8],
) -> Result<(), String> {
    Err("content:// export destinations are only supported on Android".to_string())
}
