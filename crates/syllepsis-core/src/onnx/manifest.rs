//! The model manifest: the single config-driven description of a downloadable ONNX model that
//! the whole runtime pattern keys off.
//!
//! One manifest names everything needed to fetch and run a model — its Hugging Face repo, the
//! exact files (graphs, external data, tokenizer, configs) with optional sha256s, its quantization, native
//! width, context length, RAM floor, preferred execution providers, and (for embedders) how to
//! pool and prompt. Adding a model — the optional larger LLM, a different embedder — is a new
//! manifest entry, never a code change, which is what lets the LLM and the embedder share this
//! exact machinery (llm-ai-features.md, "the same config-driven model manifest"). The built-in
//! registry below ships the embedding and generation models the app bundles.

use serde::{Deserialize, Serialize};

use crate::onnx::builtin_models;
use crate::onnx::execution_provider::ExecutionProvider;

/// What a model is for. The runtime is identical; the consuming seam differs (embeddings vs LLM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum ModelKind {
    /// Produces dense vectors behind [`crate::embeddings::EmbeddingProvider`].
    Embedding,
    /// Generates text behind [`crate::llm::LlmProvider`].
    Llm,
}

/// The weight precision an export is quantized to. Affects download size and the RAM floor; the
/// graph's contrib ops (e.g. `MatMulNBits` for int4) are what tie the export to ONNX Runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum Quantization {
    Fp32,
    Fp16,
    Int8,
    /// 4-bit weights (`MatMulNBits`) with fp32 activations and I/O — small download, and the
    /// decode/pooling math stays in `f32`. The bundled-LLM default.
    Q4,
    /// 4-bit weights with fp16 activations and I/O; smallest, but requires half-precision I/O.
    Q4F16,
    /// Mobile QAT weights with 2-bit decoder layers and fp16 activations and I/O.
    Q2F16,
}

/// How a transformer's per-token hidden states are reduced to one sentence vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum PoolingStrategy {
    /// Mean over all non-padding token vectors (bge-style, symmetric models).
    Mean,
    /// The last non-padding token's vector (Qwen3-Embedding, a causal model — the final
    /// position has attended to the whole sequence).
    LastToken,
    /// The `[CLS]` token's vector (BERT-style).
    Cls,
}

/// The job a file in the repo plays, so the cache and the session loader can find the weights,
/// the tokenizer, etc. without hard-coding filenames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum FileRole {
    /// A single `.onnx` graph. Embedders usually use this role.
    Weights,
    /// Token-id to embedding lookup graph for split causal LLM exports.
    TokenEmbeddings,
    /// Decoder graph for split causal LLM exports.
    Decoder,
    /// External weight data (`.onnx_data`) referenced by a graph too large for one file.
    WeightsData,
    /// `tokenizer.json` (Hugging Face fast tokenizer).
    Tokenizer,
    /// `tokenizer_config.json` — carries the chat template for LLMs.
    TokenizerConfig,
    /// `config.json` — architecture parameters.
    Config,
    /// `generation_config.json` — default decoding parameters for LLMs.
    GenerationConfig,
    /// Image encoder graph of a multimodal embedder; its features feed the text graph.
    VisionEncoder,
    /// `processor_config.json` — image preprocessing parameters (patch size, pooling, rescale).
    ProcessorConfig,
}

/// One file to fetch for a model, relative to its repo root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ModelFile {
    /// Path within the Hugging Face repo, e.g. `onnx/model_q4f16.onnx`.
    pub repo_path: String,
    /// What this file is.
    pub role: FileRole,
    /// Expected sha256 (lowercase hex). `None` means "not yet pinned": the file still downloads
    /// but [`verify`](super::verify) records it as unverified rather than failing — the hashes
    /// are filled from the repo's LFS metadata when a manifest is finalized.
    #[serde(default)]
    pub sha256: Option<String>,
    /// Expected size in bytes, when known (a cheap pre-hash sanity check and a UI progress total).
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

impl ModelFile {
    pub(super) fn pinned(
        repo_path: &str,
        role: FileRole,
        sha256: &str,
        size_bytes: u64,
    ) -> ModelFile {
        ModelFile {
            repo_path: repo_path.to_string(),
            role,
            sha256: Some(sha256.to_string()),
            size_bytes: Some(size_bytes),
        }
    }

    /// The bare filename (last path segment), which is what the cache stores on disk.
    pub fn file_name(&self) -> &str {
        self.repo_path.rsplit('/').next().unwrap_or(&self.repo_path)
    }
}

/// The complete, self-contained description of one downloadable model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ModelManifest {
    /// Stable local id used in config (`embedding.model_id`, `llm.local_model`) and on disk.
    pub id: String,
    /// Human-readable name for the management UI.
    pub display_name: String,
    /// Hugging Face repo, e.g. `onnx-community/gemma-4-E2B-it-ONNX`.
    pub repo: String,
    /// Repo revision to pin downloads to (a branch, tag, or commit). `main` for the POC.
    pub revision: String,
    pub kind: ModelKind,
    pub quantization: Quantization,
    /// Every file to fetch (weights + tokenizer + configs).
    pub files: Vec<ModelFile>,
    /// Native hidden size: the embedding dimension for an embedder, the model width for an LLM.
    pub hidden_size: usize,
    /// Maximum context length in tokens the export supports.
    pub max_context_tokens: usize,
    /// Approximate RAM needed to load and run; gates the optional larger models behind a check.
    pub min_ram_mb: u32,
    /// Total RAM from which the model runs without the constrained-device limits (charging-only
    /// background work, eager unload, declined heavy parts). `None`: no constrained tier, a
    /// device either meets `min_ram_mb` and runs fully or does not run the model.
    #[serde(default)]
    pub full_tier_min_ram_mb: Option<u32>,
    /// Compatible accelerated execution providers, best first; intersected with what the host
    /// offers in [`select_execution_provider`](super::execution_provider::select_execution_provider).
    /// Empty delegates to platform defaults. CPU remains the universal fallback.
    pub preferred_execution_providers: Vec<ExecutionProvider>,
    /// How to pool token states into one vector. `Some` for embedders, `None` for LLMs.
    #[serde(default)]
    pub pooling: Option<PoolingStrategy>,
    /// Instruction template wrapped around a *query* for an asymmetric embedder (queries and
    /// queries and documents differently). `{query}` is substituted. `None` for symmetric models.
    #[serde(default)]
    pub query_instruction: Option<String>,
    /// Document-side template. `{title}` and `{text}` are substituted before tokenization.
    #[serde(default)]
    pub document_instruction: Option<String>,
    /// Preferred named embedding output. Some exports return the pooled sentence vector directly.
    #[serde(default)]
    pub embedding_output_name: Option<String>,
    /// Image support of a multimodal embedder. `None` for text-only models and LLMs.
    #[serde(default)]
    pub vision: Option<VisionManifestSpec>,
}

/// What the runtime needs to know about a multimodal embedder's image path that the model's own
/// config files do not say. Architecture values (patch size, pooling kernel, rescale factor,
/// image token ids) are read at load from `processor_config.json` and `config.json`: the pinned
/// revision already fingerprints them, so a second copy here could only drift.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct VisionManifestSpec {
    /// Soft-token budgets the export was trained for; the image budget setting must be one.
    pub allowed_soft_token_budgets: Vec<usize>,
    /// Name of the vision encoder's output tensor (one row per soft token).
    pub vision_output_name: String,
    /// Name of the text graph input that receives those rows.
    pub image_features_input_name: String,
}

impl ModelManifest {
    /// The single weights graph file (`FileRole::Weights`).
    pub fn weights_file(&self) -> Option<&ModelFile> {
        self.files.iter().find(|f| f.role == FileRole::Weights)
    }

    /// Token embedding graph for split decoder LLM exports.
    pub fn token_embeddings_file(&self) -> Option<&ModelFile> {
        self.files
            .iter()
            .find(|f| f.role == FileRole::TokenEmbeddings)
    }

    /// Decoder graph for split decoder LLM exports.
    pub fn decoder_file(&self) -> Option<&ModelFile> {
        self.files.iter().find(|f| f.role == FileRole::Decoder)
    }

    /// The graph file to run for text generation.
    pub fn llm_decoder_graph_file(&self) -> Option<&ModelFile> {
        self.decoder_file().or_else(|| self.weights_file())
    }

    /// The tokenizer file (`FileRole::Tokenizer`).
    pub fn tokenizer_file(&self) -> Option<&ModelFile> {
        self.files.iter().find(|f| f.role == FileRole::Tokenizer)
    }

    /// `config.json` (`FileRole::Config`).
    pub fn config_file(&self) -> Option<&ModelFile> {
        self.files.iter().find(|f| f.role == FileRole::Config)
    }

    /// The image encoder graph of a multimodal embedder (`FileRole::VisionEncoder`).
    pub fn vision_encoder_file(&self) -> Option<&ModelFile> {
        self.files
            .iter()
            .find(|f| f.role == FileRole::VisionEncoder)
    }

    /// The files a device that never embeds images needs: every file but the vision encoder
    /// graph and its external data. Same id, so it shares the full manifest's cache directory;
    /// a later full download adds only the encoder.
    pub fn without_vision_encoder_files(&self) -> ModelManifest {
        let encoder_data_name = self
            .vision_encoder_file()
            .map(|encoder| external_data_file_name(encoder.file_name()));
        let mut text_only = self.clone();
        text_only.files.retain(|file| {
            file.role != FileRole::VisionEncoder
                && !(file.role == FileRole::WeightsData
                    && Some(file.file_name()) == encoder_data_name.as_deref())
        });
        text_only
    }

    /// `processor_config.json` (`FileRole::ProcessorConfig`).
    pub fn processor_config_file(&self) -> Option<&ModelFile> {
        self.files
            .iter()
            .find(|f| f.role == FileRole::ProcessorConfig)
    }
}

/// The external-data file ORT loads beside `graph_file_name`: the Hugging Face ONNX exports name
/// it after the graph with a `_data` suffix (`model.onnx` → `model.onnx_data`).
fn external_data_file_name(graph_file_name: &str) -> String {
    format!("{graph_file_name}_data")
}

/// All models the app ships knowledge of. Downloaded lazily on first use; nothing here implies
/// the bytes are present (see [`ModelCache`](super::cache::ModelCache)).
pub fn builtin_manifests() -> Vec<ModelManifest> {
    vec![
        builtin_models::embeddinggemma_2(),
        builtin_models::gemma_4_e2b(),
    ]
}

/// Look up a built-in manifest by its [`ModelManifest::id`].
pub fn builtin(id: &str) -> Option<ModelManifest> {
    let canonical_id = if LEGACY_EMBEDDING_MODEL_IDS.contains(&id) {
        EMBEDDINGGEMMA_ID
    } else {
        id
    };
    builtin_manifests()
        .into_iter()
        .find(|manifest| manifest.id == canonical_id)
}

/// Stable id of the bundled local LLM (Phase 3).
pub const BUNDLED_LLM_ID: &str = "gemma-4-e2b";
/// Stable id of the default ONNX embedder (Phase 2).
pub const EMBEDDINGGEMMA_ID: &str = "embeddinggemma-2";
/// Earlier defaults, retained only as read-time aliases so an old book never loses search/graph
/// functionality before its config migration is persisted.
pub const LEGACY_QWEN3_EMBEDDING_ID: &str = "qwen3-embedding-0.6b";
pub const LEGACY_EMBEDDINGGEMMA_300M_ID: &str = "embeddinggemma-300m";
/// Every retired embedder id that resolves to [`EMBEDDINGGEMMA_ID`].
pub const LEGACY_EMBEDDING_MODEL_IDS: &[&str] =
    &[LEGACY_QWEN3_EMBEDDING_ID, LEGACY_EMBEDDINGGEMMA_300M_ID];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_only_manifest_drops_exactly_the_vision_encoder_and_its_data() {
        let full = builtin(EMBEDDINGGEMMA_ID).unwrap();
        let text_only = full.without_vision_encoder_files();
        let names: Vec<&str> = text_only
            .files
            .iter()
            .map(|file| file.file_name())
            .collect();
        assert!(!names.contains(&"vision_encoder_quantized.onnx"));
        assert!(!names.contains(&"vision_encoder_quantized.onnx_data"));
        assert!(names.contains(&"model_quantized.onnx"));
        assert!(names.contains(&"model_quantized.onnx_data"));
        assert!(names.contains(&"tokenizer.json"));
        assert_eq!(text_only.files.len(), full.files.len() - 2);
        assert_eq!(text_only.id, full.id);
        // A text-only model has nothing to drop.
        let llm = builtin(BUNDLED_LLM_ID).unwrap();
        assert_eq!(llm.without_vision_encoder_files(), llm);
    }

    #[test]
    fn registry_has_one_embedder_and_one_llm() {
        let all = builtin_manifests();
        assert_eq!(
            all.iter()
                .filter(|m| m.kind == ModelKind::Embedding)
                .count(),
            1
        );
        assert_eq!(all.iter().filter(|m| m.kind == ModelKind::Llm).count(), 1);
    }

    #[test]
    fn lookup_by_id_round_trips() {
        let m = builtin(BUNDLED_LLM_ID).expect("bundled llm present");
        assert_eq!(m.kind, ModelKind::Llm);
        assert_eq!(m.quantization, Quantization::Q2F16);
        for legacy_id in LEGACY_EMBEDDING_MODEL_IDS {
            assert_eq!(builtin(legacy_id).unwrap().id, EMBEDDINGGEMMA_ID);
        }
        assert!(builtin("no-such-model").is_none());
    }

    #[test]
    fn embeddinggemma_has_document_and_query_prompts() {
        let m = builtin(EMBEDDINGGEMMA_ID).unwrap();
        assert_eq!(m.pooling, Some(PoolingStrategy::Mean));
        assert!(m.query_instruction.as_ref().unwrap().contains("{query}"));
        assert!(m.document_instruction.as_ref().unwrap().contains("{text}"));
        assert_eq!(m.hidden_size, 768);
        assert_eq!(m.max_context_tokens, 8_192);
    }

    #[test]
    fn embeddinggemma_2_ships_a_vision_encoder_and_its_configs() {
        let m = builtin(EMBEDDINGGEMMA_ID).unwrap();
        let vision = m.vision.as_ref().expect("multimodal embedder");
        assert_eq!(vision.allowed_soft_token_budgets, [70, 140, 280, 560, 1120]);
        assert!(m.vision_encoder_file().is_some());
        assert!(m.processor_config_file().is_some());
        assert!(m.config_file().is_some());
        assert_eq!(
            m.files
                .iter()
                .filter(|f| f.role == FileRole::WeightsData)
                .count(),
            2
        );
    }

    #[test]
    fn every_model_has_runnable_graph_and_a_tokenizer() {
        for m in builtin_manifests() {
            let has_graph = match m.kind {
                ModelKind::Embedding => m.weights_file().is_some(),
                ModelKind::Llm => m.llm_decoder_graph_file().is_some(),
            };
            assert!(has_graph, "{} lacks runnable graph", m.id);
            assert!(m.tokenizer_file().is_some(), "{} lacks a tokenizer", m.id);
        }
    }

    #[test]
    fn every_builtin_model_file_has_pinned_integrity_metadata() {
        for manifest in builtin_manifests() {
            for file in &manifest.files {
                assert!(
                    file.sha256
                        .as_ref()
                        .is_some_and(|hash| hash.len() == 64
                            && hash.chars().all(|ch| ch.is_ascii_hexdigit())),
                    "{}:{} lacks a pinned sha256",
                    manifest.id,
                    file.repo_path
                );
                assert!(
                    file.size_bytes.is_some_and(|size| size > 0),
                    "{}:{} lacks a positive size",
                    manifest.id,
                    file.repo_path
                );
            }
        }
    }

    #[test]
    fn gemma_manifest_matches_split_text_export() {
        let m = builtin(BUNDLED_LLM_ID).unwrap();
        assert_eq!(m.repo, "onnx-community/gemma-4-E2B-it-qat-mobile-ONNX");
        assert_eq!(m.quantization, Quantization::Q2F16);
        assert_eq!(
            m.token_embeddings_file().unwrap().repo_path,
            "onnx/embed_tokens_q2f16.onnx"
        );
        assert_eq!(
            m.decoder_file().unwrap().repo_path,
            "onnx/decoder_model_merged_q2f16.onnx"
        );
        assert_eq!(
            m.files
                .iter()
                .filter(|f| f.role == FileRole::WeightsData)
                .count(),
            2
        );
    }

    #[test]
    fn file_name_strips_repo_subdir() {
        let f = ModelFile::pinned(
            "onnx/model_q4f16.onnx",
            FileRole::Weights,
            &"0".repeat(64),
            1,
        );
        assert_eq!(f.file_name(), "model_q4f16.onnx");
    }

    #[test]
    fn manifest_serializes_to_yaml_round_trip() {
        // Manifests live in config, so they must survive a serde round trip cleanly.
        let m = builtin(BUNDLED_LLM_ID).unwrap();
        let yaml = serde_yaml::to_string(&m).unwrap();
        let back: ModelManifest = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(m, back);
    }
}
