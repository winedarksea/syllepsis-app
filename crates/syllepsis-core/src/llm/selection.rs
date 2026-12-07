//! Choosing the in-process LLM provider for a book.
//!
//! Mirrors [`embeddings::selection`](crate::embeddings::selection). Cloud providers are *not*
//! constructed here: the shell owns cloud/local-server HTTP execution with keychain credentials and
//! only their results re-enter the core. From core's perspective, the bundled local model is the
//! only in-process generation provider; missing local model setup is a visible error.

use std::path::Path;

use crate::config::LlmConfig;
use crate::error::{CoreError, CoreResult};
use crate::llm::LlmProvider;
use crate::onnx::{
    check_model_fits_device_memory, manifest, total_physical_memory_mb, ModelManifest,
};

/// The config value of [`LlmConfig::provider`] that selects the bundled local ONNX model.
pub const LOCAL_PROVIDER: &str = "local";

/// Pick the in-process LLM provider given the (optional) local models directory and config,
/// gated on this device's measured RAM.
pub fn select_llm_provider(
    models_root: Option<&Path>,
    cfg: &LlmConfig,
) -> CoreResult<Box<dyn LlmProvider>> {
    select_llm_provider_for_device(models_root, cfg, total_physical_memory_mb())
}

/// [`select_llm_provider`] with the device's total RAM passed in, so tests can pose as a small
/// device. The RAM gate runs before any cache I/O: a device that cannot hold the model gets
/// [`CoreError::InsufficientDeviceMemory`], never a misleading "not downloaded".
pub fn select_llm_provider_for_device(
    models_root: Option<&Path>,
    cfg: &LlmConfig,
    device_total_mb: Option<u64>,
) -> CoreResult<Box<dyn LlmProvider>> {
    if !cfg.enabled {
        return Err(CoreError::Llm("LLM features are disabled".to_string()));
    }
    if cfg.provider != LOCAL_PROVIDER {
        return Err(CoreError::Llm(format!(
            "provider {} is not an in-process local LLM; use the cloud/server LLM path",
            cfg.provider
        )));
    }
    let manifest = manifest::builtin(&cfg.local_model).ok_or_else(|| {
        CoreError::Llm(format!(
            "unknown local LLM model manifest: {}",
            cfg.local_model
        ))
    })?;
    // Runtime-neutral, so it sits ahead of the ONNX-only path: a future phone runtime reuses it.
    check_model_fits_device_memory(&manifest, device_total_mb)?;

    onnx_provider(models_root, &manifest, cfg)
}

/// Attempt to build the ONNX LLM provider for an already RAM-checked manifest.
#[cfg(feature = "onnx")]
fn onnx_provider(
    models_root: Option<&Path>,
    manifest: &ModelManifest,
    cfg: &LlmConfig,
) -> CoreResult<Box<dyn LlmProvider>> {
    use crate::llm::onnx::OnnxLlmProvider;
    use crate::onnx::ModelCache;

    let models_root = models_root.ok_or_else(|| {
        CoreError::Llm("no local LLM model cache directory is configured".to_string())
    })?;
    let cache = ModelCache::new(models_root);
    if !cache.is_cached(manifest) {
        let missing_files = cache
            .missing_files(manifest)
            .into_iter()
            .map(|file| file.file_name().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(CoreError::Llm(format!(
            "local LLM model {} is not ready in {}; missing or wrong-size files: {}",
            manifest.id,
            cache.root().display(),
            missing_files
        )));
    }
    tracing::info!(
        model = %manifest.id,
        cache_root = %cache.root().display(),
        "local LLM cache ready; loading provider"
    );
    OnnxLlmProvider::load(&cache, manifest, cfg.max_new_tokens)
        .map(|provider| Box::new(provider) as Box<dyn LlmProvider>)
        .map_err(|error| {
            CoreError::Llm(format!(
                "failed to load local LLM model {} from {}: {}",
                manifest.id,
                cache.root().display(),
                error
            ))
        })
}

#[cfg(not(feature = "onnx"))]
fn onnx_provider(
    _models_root: Option<&Path>,
    manifest: &ModelManifest,
    _cfg: &LlmConfig,
) -> CoreResult<Box<dyn LlmProvider>> {
    Err(CoreError::Llm(format!(
        "local LLM model {} cannot run because this build was compiled without ONNX support",
        manifest.id
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_when_provider_is_not_local() {
        let cfg = LlmConfig {
            provider: "anthropic".to_string(),
            ..Default::default()
        };
        let err = match select_llm_provider(None, &cfg) {
            Ok(_) => panic!("non-local provider should not build an in-process LLM provider"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("cloud/server LLM path"));
    }

    #[test]
    fn errors_when_local_requested_but_model_absent() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = LlmConfig {
            provider: LOCAL_PROVIDER.to_string(),
            ..Default::default()
        };
        let err = match select_llm_provider(Some(dir.path()), &cfg) {
            Ok(_) => panic!("missing local model should not build an LLM provider"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("local LLM model"));
    }

    fn local_llm_config() -> LlmConfig {
        LlmConfig {
            provider: LOCAL_PROVIDER.to_string(),
            ..Default::default()
        }
    }

    fn required_llm_ram_mb(cfg: &LlmConfig) -> u64 {
        u64::from(manifest::builtin(&cfg.local_model).unwrap().min_ram_mb)
    }

    #[test]
    fn ram_gate_error_comes_before_the_not_cached_error() {
        // An empty cache would fail as "not ready"; the small device must be told about RAM first.
        let dir = tempfile::tempdir().unwrap();
        let cfg = local_llm_config();
        let small_device_mb = required_llm_ram_mb(&cfg) - 1;
        let err =
            match select_llm_provider_for_device(Some(dir.path()), &cfg, Some(small_device_mb)) {
                Ok(_) => panic!("a device below min_ram_mb must not load the LLM"),
                Err(err) => err,
            };
        assert!(
            matches!(err, CoreError::InsufficientDeviceMemory { device_mb, .. } if device_mb == small_device_mb),
            "expected the RAM gate, got {err:?}"
        );
    }

    #[test]
    fn device_with_enough_ram_reaches_the_cache_check() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = local_llm_config();
        let err = match select_llm_provider_for_device(
            Some(dir.path()),
            &cfg,
            Some(required_llm_ram_mb(&cfg)),
        ) {
            Ok(_) => panic!("an empty cache must not load the LLM"),
            Err(err) => err,
        };
        assert!(
            matches!(err, CoreError::Llm(_)),
            "expected the not-ready (or no-ONNX) error, got {err:?}"
        );
    }
}
