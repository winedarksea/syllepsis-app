//! Debug-build-only measurement of the embedder's peak memory and speed under several session
//! tunings, driven by `scripts/android-device-test/embedding-memory-probe.sh` (WU2 of the Android
//! embedder plan). Synthetic input only; it never reads the open book.

use serde::Serialize;
use tauri::{AppHandle, Manager};

use syllepsis_core::onnx::{self, OnnxSessionTuning};

use crate::local_ai::DeviceConditions;
use crate::state::{models_root_from_app_data, AppState};

#[derive(Debug, Serialize)]
pub struct EmbeddingMemoryProbeReport {
    pub device_total_ram_mb: Option<u64>,
    /// Conditions just before the first load: free memory beside the WebView and open book.
    pub conditions_before: DeviceConditions,
    pub runs: serde_json::Value,
}

/// Empty `tunings` runs the built-in comparison set. Release builds refuse: the probe loads the
/// model several times over and is a measurement tool, not a feature.
#[tauri::command]
pub async fn embedding_memory_probe(
    app: AppHandle,
    tunings: Option<Vec<OnnxSessionTuning>>,
) -> Result<EmbeddingMemoryProbeReport, String> {
    if !cfg!(debug_assertions) {
        return Err("the embedding memory probe runs only in debug builds".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // Free the worker's own copy first so it does not inflate the baseline.
        state.local_ai.request_model_unload();
        let conditions_before = state.local_ai.fresh_device_conditions();
        let app_data_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| format!("resolve app data dir: {error}"))?;
        let runs = syllepsis_core::embeddings::run_embedding_memory_probe(
            &models_root_from_app_data(&app_data_dir),
            onnx::EMBEDDINGGEMMA_ID,
            &tunings.unwrap_or_default(),
        )
        .map_err(|error| error.to_string())?;
        Ok(EmbeddingMemoryProbeReport {
            device_total_ram_mb: onnx::total_physical_memory_mb(),
            conditions_before,
            runs,
        })
    })
    .await
    .map_err(|error| format!("memory probe worker failed: {error}"))?
}
