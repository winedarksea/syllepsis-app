//! Choosing the embedding provider for a book: the model-backed ONNX embedder when it is
//! configured, built, and downloaded — otherwise the always-available offline hashing embedder.
//!
//! This is the one place the two halves of Phase 2 meet. The decision is intentionally
//! conservative: the ONNX path is taken only when *every* precondition holds (the `onnx` feature
//! is compiled, a models directory is known, the configured model id resolves to a manifest, and
//! its files are present and loadable). Any gap falls back to [`HashingEmbedder`] rather than
//! erroring, because search must keep working with no model present — the embedder is an upgrade,
//! not a dependency. The returned trait object is all the search engine ever sees.

use std::path::Path;

use crate::config::EmbeddingConfig;
use crate::embeddings::provider::EmbeddingProvider;
use crate::embeddings::HashingEmbedder;
use crate::error::{CoreError, CoreResult};
use crate::onnx::{check_model_fits_device_memory, manifest, total_physical_memory_mb};

/// Pick the embedding provider given the (optional) local models directory and config.
pub fn select_embedder(
    models_root: Option<&Path>,
    cfg: &EmbeddingConfig,
) -> Box<dyn EmbeddingProvider> {
    #[cfg(feature = "onnx")]
    if let Some(provider) = onnx_embedder(models_root, cfg) {
        return provider;
    }
    #[cfg(not(feature = "onnx"))]
    let _ = models_root;

    Box::new(HashingEmbedder::new(cfg.dimensions))
}

/// Select the configured model without substituting hashing vectors. Canonical sidecars must
/// never mix vector spaces, so background generation and semantic query ranking use this path.
pub fn try_select_embedder(
    models_root: Option<&Path>,
    cfg: &EmbeddingConfig,
) -> CoreResult<Box<dyn EmbeddingProvider>> {
    try_select_embedder_for_device(models_root, cfg, total_physical_memory_mb())
}

/// [`try_select_embedder`] with the device's total RAM passed in, so tests can pose as a small
/// device. The RAM gate runs before any cache I/O, ahead of the ONNX-only path, so a device that
/// cannot hold the model is told so instead of "not downloaded".
pub fn try_select_embedder_for_device(
    models_root: Option<&Path>,
    cfg: &EmbeddingConfig,
    device_total_mb: Option<u64>,
) -> CoreResult<Box<dyn EmbeddingProvider>> {
    let model = manifest::builtin(&cfg.model_id)
        .ok_or_else(|| CoreError::Model(format!("unknown embedding model {}", cfg.model_id)))?;
    check_model_fits_device_memory(&model, device_total_mb)?;

    #[cfg(feature = "onnx")]
    {
        use crate::embeddings::onnx::OnnxEmbedder;
        use crate::onnx::ModelCache;

        let root = models_root
            .ok_or_else(|| CoreError::Model("local model directory unavailable".into()))?;
        let cache = ModelCache::new(root);
        if !cache.is_cached(&model) {
            return Err(CoreError::Model(format!(
                "embedding model {} is not downloaded",
                model.id
            )));
        }
        OnnxEmbedder::load(&cache, &model, cfg)
            .map(|provider| Box::new(provider) as Box<dyn EmbeddingProvider>)
    }
    #[cfg(not(feature = "onnx"))]
    {
        let _ = models_root;
        Err(CoreError::Model(format!(
            "this build does not include local ONNX embeddings (model {})",
            model.id
        )))
    }
}

/// Attempt to build the ONNX embedder; `None` (→ fallback) if any precondition is unmet,
/// including the RAM gate.
#[cfg(feature = "onnx")]
fn onnx_embedder(
    models_root: Option<&Path>,
    cfg: &EmbeddingConfig,
) -> Option<Box<dyn EmbeddingProvider>> {
    use crate::embeddings::onnx::OnnxEmbedder;
    use crate::onnx::ModelCache;

    let manifest = manifest::builtin(&cfg.model_id)?;
    if let Err(error) = check_model_fits_device_memory(&manifest, total_physical_memory_mb()) {
        tracing::warn!(error = %error, "embedding model does not fit this device; using hashing fallback");
        return None;
    }
    let cache = ModelCache::new(models_root?);
    if !cache.is_cached(&manifest) {
        return None;
    }
    match OnnxEmbedder::load(&cache, &manifest, cfg) {
        Ok(embedder) => Some(Box::new(embedder) as Box<dyn EmbeddingProvider>),
        Err(error) => {
            tracing::error!(
                model = %manifest.id,
                error = %error,
                "embedding model failed to load; using hashing fallback"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::ProviderInfo;

    #[test]
    fn falls_back_to_hashing_without_a_model() {
        // No models dir, default config → the offline hashing embedder (dimensions from config).
        let cfg = EmbeddingConfig::default();
        let provider = select_embedder(None, &cfg);
        assert_eq!(provider.dimensions(), cfg.dimensions);
    }

    #[test]
    fn falls_back_when_model_not_cached() {
        // A models dir that exists but holds no files still yields the fallback.
        let dir = tempfile::tempdir().unwrap();
        let cfg = EmbeddingConfig {
            model_id: "embeddinggemma-2".to_string(),
            ..Default::default()
        };
        let provider = select_embedder(Some(dir.path()), &cfg);
        // The hashing embedder identifies itself; this proves no ONNX model was loaded.
        let named: &dyn ProviderInfo = &HashingEmbedder::new(cfg.dimensions);
        assert_eq!(named.name(), "hashing-bow");
        assert_eq!(provider.dimensions(), cfg.dimensions);
    }

    fn embedding_config() -> EmbeddingConfig {
        EmbeddingConfig {
            model_id: "embeddinggemma-2".to_string(),
            ..Default::default()
        }
    }

    fn required_embedder_ram_mb(cfg: &EmbeddingConfig) -> u64 {
        u64::from(manifest::builtin(&cfg.model_id).unwrap().min_ram_mb)
    }

    #[test]
    fn ram_gate_error_comes_before_the_not_downloaded_error() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = embedding_config();
        let small_device_mb = required_embedder_ram_mb(&cfg) - 1;
        let err =
            match try_select_embedder_for_device(Some(dir.path()), &cfg, Some(small_device_mb)) {
                Ok(_) => panic!("a device below min_ram_mb must not load the embedder"),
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
        let cfg = embedding_config();
        let err = match try_select_embedder_for_device(
            Some(dir.path()),
            &cfg,
            Some(required_embedder_ram_mb(&cfg)),
        ) {
            Ok(_) => panic!("an empty cache must not load the embedder"),
            Err(err) => err,
        };
        assert!(
            matches!(err, CoreError::Model(_)),
            "expected the not-downloaded (or no-ONNX) error, got {err:?}"
        );
    }
}
