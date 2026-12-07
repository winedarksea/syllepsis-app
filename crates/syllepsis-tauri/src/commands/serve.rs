//! Tauri commands for controlling the embedded search API server.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

use crate::{search_api_config::SearchApiConfig, server, state::AppState};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchApiStatus {
    pub enabled: bool,
    pub port: u16,
    pub token: Option<String>,
    pub rest_url: String,
    pub mcp_url: String,
}

fn app_data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("resolve app data dir: {e}"))
}

#[tauri::command]
pub fn search_api_status(app: AppHandle) -> Result<SearchApiStatus, String> {
    let dir = app_data_dir(&app)?;
    let cfg = SearchApiConfig::load(&dir);
    Ok(status_from_cfg(&cfg))
}

/// Enable or disable the API. Async so awaiting the old listener's shutdown never blocks the UI
/// thread; the server mutex is held throughout, so concurrent toggles run one after another.
#[tauri::command]
pub async fn set_search_api_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<SearchApiStatus, String> {
    let dir = app_data_dir(&app)?;
    let mut running_server = state.search_api_server.lock().await;
    let mut cfg = SearchApiConfig::load(&dir);

    if enabled && cfg.token.is_none() {
        cfg.generate_token()?;
    }
    cfg.enabled = enabled;
    cfg.save(&dir)?;

    // Stop any running instance first (the port or token may have changed).
    if let Some(handle) = running_server.take() {
        handle.stop().await;
    }
    if enabled {
        *running_server = Some(start_or_record_disabled(app, &dir, &mut cfg)?);
    }
    Ok(status_from_cfg(&cfg))
}

#[tauri::command]
pub async fn regenerate_search_api_token(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SearchApiStatus, String> {
    let dir = app_data_dir(&app)?;
    let mut running_server = state.search_api_server.lock().await;
    let mut cfg = SearchApiConfig::load(&dir);
    cfg.generate_token()?;
    cfg.save(&dir)?;

    // Restart the server with the new token if it's running.
    if cfg.enabled {
        if let Some(handle) = running_server.take() {
            handle.stop().await;
        }
        *running_server = Some(start_or_record_disabled(app, &dir, &mut cfg)?);
    }
    Ok(status_from_cfg(&cfg))
}

/// Start the server; when that fails, persist `enabled = false` before returning the error, so
/// settings never show the API as on while nothing is listening. Also used by the boot path.
pub(crate) fn start_or_record_disabled(
    app: AppHandle,
    dir: &std::path::Path,
    cfg: &mut SearchApiConfig,
) -> Result<server::ServerHandle, String> {
    server::start(app, Arc::new(cfg.clone())).map_err(|start_error| {
        cfg.enabled = false;
        match cfg.save(dir) {
            Ok(()) => start_error,
            Err(save_error) => {
                format!("{start_error} (and could not record the API as off: {save_error})")
            }
        }
    })
}

fn status_from_cfg(cfg: &SearchApiConfig) -> SearchApiStatus {
    let base = format!("http://127.0.0.1:{}", cfg.port);
    SearchApiStatus {
        enabled: cfg.enabled,
        port: cfg.port,
        token: cfg.token.clone(),
        rest_url: format!("{base}/api"),
        mcp_url: format!("{base}/mcp"),
    }
}
