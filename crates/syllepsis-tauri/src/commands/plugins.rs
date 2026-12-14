//! Commands for the WASM plugin system: discovery, code-block rendering, and plugin-sourced
//! imports. The heavy lifting lives in `syllepsis_core::app::plugin` and the core plugin host; this
//! file is the Tauri-shaped shell around it (state access, file I/O, error stringification).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::{AppHandle, Manager, State};

use syllepsis_core::app::plugin::{self as app_plugin, PluginDescriptor};
use syllepsis_core::app::text_import::{TextImportOptions, TextImportPreview};
#[cfg(not(target_os = "android"))]
use syllepsis_core::config::PluginSandboxConfig;
#[cfg(not(target_os = "android"))]
use syllepsis_core::plugin::PluginHost;
use syllepsis_core::plugin::PluginRegistry;

#[cfg(not(target_os = "android"))]
use crate::book_lock::lock_book;
use crate::commands::text_import::PickedFileAllowlist;
use crate::state::AppState;

/// Dev/test override for the built-in plugin directory (mirrors `SYLLEPSIS_MODEL_CACHE`). When set,
/// it replaces the bundled-resource lookup so a freshly built `.wasm` can be pointed at directly.
pub const PLUGIN_DIR_ENV_VAR: &str = "SYLLEPSIS_PLUGIN_DIR";

/// The app-level plugin runtime: the discovered registry plus the loaded WASM host. Built once at
/// startup and shared as Tauri state (its methods take `&self`).
///
/// On Android there is no `extism` (wasmtime has no backend there — see the Cargo.toml target
/// split), so the host is absent: discovery still works but every plugin execution path reports
/// plugins as unsupported. Call sites go through [`PluginRuntime::set_book_root`] and
/// [`PluginRuntime::render_code_block`] so this file holds all the target gating.
pub struct PluginRuntime {
    pub registry: PluginRegistry,
    #[cfg(not(target_os = "android"))]
    pub host: PluginHost,
    /// Persisted set of disabled plugin ids. Snapshot before passing to WASM to release the lock.
    pub disabled_ids: Mutex<HashSet<String>>,
    /// Where the disabled set is persisted across launches.
    prefs_path: PathBuf,
}

impl PluginRuntime {
    /// Discover and load all plugins from the bundled and user directories. Loads the disabled set
    /// from `prefs_path` if it exists (silently defaults to empty on any read/parse error).
    pub fn load(
        builtin_dir: Option<PathBuf>,
        user_dir: Option<PathBuf>,
        prefs_path: PathBuf,
    ) -> PluginRuntime {
        let disabled_ids: HashSet<String> = std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default()
            .into_iter()
            .collect();

        let registry = PluginRegistry::discover(builtin_dir.as_deref(), user_dir.as_deref());
        if registry.all().is_empty() {
            tracing::info!("no plugins discovered");
        } else {
            for plugin in registry.all() {
                tracing::info!(
                    id = %plugin.manifest.id,
                    version = %plugin.manifest.version,
                    "discovered plugin"
                );
            }
        }
        #[cfg(not(target_os = "android"))]
        let host = PluginHost::load(&registry, &PluginSandboxConfig::default());
        PluginRuntime {
            registry,
            #[cfg(not(target_os = "android"))]
            host,
            disabled_ids: Mutex::new(disabled_ids),
            prefs_path,
        }
    }

    /// Point the note-write host functions at the open book. No-op on Android (no WASM host).
    pub fn set_book_root(&self, root: Option<PathBuf>) {
        #[cfg(not(target_os = "android"))]
        self.host.set_book_root(root);
        #[cfg(target_os = "android")]
        let _ = root;
    }

    /// Render a fenced code block via the enabled renderer plugin that claims `language`,
    /// or `None` if no plugin claims it (always `None` on Android — no WASM host).
    pub fn render_code_block(&self, language: &str, code: &str) -> Option<String> {
        #[cfg(not(target_os = "android"))]
        {
            // Snapshot disabled set before entering WASM (releases the lock before the call).
            let disabled = self.disabled_ids.lock().unwrap().clone();
            app_plugin::run_render_plugin(&self.host, &self.registry, &disabled, language, code)
                .ok()
        }
        #[cfg(target_os = "android")]
        {
            let _ = (language, code);
            None
        }
    }
}

/// Resolve the built-in (bundled resource) and user plugin directories for this app install.
///
/// Resolution order for the built-in dir:
///   1. `SYLLEPSIS_PLUGIN_DIR` env var (explicit override for any environment)
///   2. `<resource_dir>/plugins` (production bundle)
///   3. `<workspace-root>/plugins/dist` (debug builds only, found via `CARGO_MANIFEST_DIR`)
pub fn plugin_dirs(app: &AppHandle) -> (Option<PathBuf>, Option<PathBuf>) {
    let builtin = if let Some(v) = std::env::var_os(PLUGIN_DIR_ENV_VAR).filter(|v| !v.is_empty()) {
        Some(PathBuf::from(v))
    } else {
        let resource_candidate = app
            .path()
            .resource_dir()
            .ok()
            .map(|dir| dir.join("plugins"));
        // Use the resource dir only if it actually exists (it won't in a `cargo tauri dev` run).
        match resource_candidate.filter(|p| p.is_dir()) {
            Some(p) => Some(p),
            None => dev_builtin_fallback(),
        }
    };

    let user = app
        .path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("plugins"));
    (builtin, user)
}

/// In debug builds, locate `plugins/dist` relative to the workspace root using the crate's
/// compile-time manifest path. Returns `None` in release builds or if the directory is absent.
fn dev_builtin_fallback() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    {
        // CARGO_MANIFEST_DIR = <workspace>/crates/syllepsis-tauri at compile time.
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let candidate = manifest.join("../../plugins/dist");
        std::fs::canonicalize(candidate).ok().filter(|p| p.is_dir())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// Persist the disabled-ids set to `prefs_path` as a JSON array of strings.
fn save_disabled_ids(path: &PathBuf, ids: &HashSet<String>) -> Result<(), String> {
    let list: Vec<&String> = ids.iter().collect();
    let json = serde_json::to_string(&list).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("save plugin prefs: {e}"))
}

/// WASM plugins run only where the Extism host is compiled (desktop). Android has no host, so no
/// plugin is offered as an import source there.
const WASM_PLUGINS_RUNNABLE_ON_THIS_PLATFORM: bool = !cfg!(target_os = "android");

/// List every installed plugin (for the Settings panel and the editor's language map).
/// Each descriptor's `enabled` field reflects the current disabled set.
#[tauri::command]
pub fn list_plugins(plugins: State<PluginRuntime>) -> Vec<PluginDescriptor> {
    let disabled = plugins.disabled_ids.lock().unwrap();
    app_plugin::list_plugins(
        &plugins.registry,
        &disabled,
        WASM_PLUGINS_RUNNABLE_ON_THIS_PLATFORM,
    )
}

/// Enable or disable a plugin by id. The change takes effect immediately for all subsequent
/// render and import calls; the preference is persisted across launches.
#[tauri::command]
pub fn set_plugin_enabled(
    plugins: State<PluginRuntime>,
    plugin_id: String,
    enabled: bool,
) -> Result<(), String> {
    let mut ids = plugins.disabled_ids.lock().unwrap();
    if enabled {
        ids.remove(&plugin_id);
    } else {
        ids.insert(plugin_id);
    }
    save_disabled_ids(&plugins.prefs_path, &ids)
}

/// Install a plugin into the user plugin directory as `<id>/{plugin.json, <entry>.wasm}`, the
/// layout discovery scans. `source_path` must be a file the user picked in a dialog: the plugin's
/// `.wasm` (its sibling `plugin.json` is read with it) or its `plugin.json`. Returns the plugin's
/// display name. The plugin loads on next launch.
#[tauri::command]
pub fn install_user_plugin(
    app: AppHandle,
    picked_files: State<PickedFileAllowlist>,
    source_path: String,
) -> Result<String, String> {
    let user_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app_data_dir: {e}"))?
        .join("plugins");
    install_picked_plugin(&picked_files, &user_dir, &source_path)
}

/// Install from a webview-supplied path only if the user picked it, so an injected script cannot
/// install an arbitrary on-disk module as a plugin.
fn install_picked_plugin(
    picked_files: &PickedFileAllowlist,
    user_plugin_dir: &Path,
    source_path: &str,
) -> Result<String, String> {
    let picked_source = picked_files.require_picked_file(source_path)?;
    let manifest = syllepsis_core::plugin::install_user_plugin(user_plugin_dir, &picked_source)
        .map_err(|e| e.to_string())?;
    Ok(manifest.name)
}

/// Render a fenced code block with the renderer plugin that claims `language`. Returns the
/// plugin's HTML, which the frontend sanitizes before displaying.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub fn run_render_plugin(
    state: State<AppState>,
    plugins: State<PluginRuntime>,
    language: String,
    code: String,
) -> Result<String, String> {
    // Keep the note-write host functions pointed at the open book (harmless if unused here).
    if let Some(book) = lock_book(&state.book).as_ref() {
        plugins.host.set_book_root(Some(book.root.clone()));
    }
    // Snapshot disabled set before entering WASM (releases the lock before the call).
    let disabled = plugins.disabled_ids.lock().unwrap().clone();
    app_plugin::run_render_plugin(
        &plugins.host,
        &plugins.registry,
        &disabled,
        &language,
        &code,
    )
    .map_err(|e| e.to_string())
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn run_render_plugin(
    _state: State<AppState>,
    _plugins: State<PluginRuntime>,
    _language: String,
    _code: String,
) -> Result<String, String> {
    Err("WASM plugins are not supported on Android".to_string())
}

/// Run an import-source plugin over a chosen file and return a text-import preview, so the rest of
/// the Note Importer flow (chunk + commit) is identical to a pasted/text-file import.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub fn preview_plugin_import(
    state: State<AppState>,
    plugins: State<PluginRuntime>,
    picked_files: State<PickedFileAllowlist>,
    plugin_id: String,
    path: String,
    options: TextImportOptions,
) -> Result<TextImportPreview, String> {
    if let Some(book) = lock_book(&state.book).as_ref() {
        plugins.host.set_book_root(Some(book.root.clone()));
    }
    let bytes = read_picked_plugin_import_file(&picked_files, &path)?;
    // Snapshot disabled set before entering WASM (releases the lock before the call).
    let disabled = plugins.disabled_ids.lock().unwrap().clone();
    app_plugin::import_via_plugin(
        &plugins.host,
        &plugins.registry,
        &disabled,
        &plugin_id,
        &bytes,
        &options,
    )
    .map_err(|e| e.to_string())
}

/// Read the file to import only if the user picked it in a dialog (the webview supplies the path).
#[cfg(not(target_os = "android"))]
fn read_picked_plugin_import_file(
    picked_files: &PickedFileAllowlist,
    path: &str,
) -> Result<Vec<u8>, String> {
    let canonical_path = picked_files.require_picked_file(path)?;
    std::fs::read(&canonical_path).map_err(|e| format!("read import file {path}: {e}"))
}

#[cfg(target_os = "android")]
#[tauri::command]
pub fn preview_plugin_import(
    _state: State<AppState>,
    _plugins: State<PluginRuntime>,
    _plugin_id: String,
    _path: String,
    _options: TextImportOptions,
) -> Result<TextImportPreview, String> {
    Err("WASM plugins are not supported on Android".to_string())
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
