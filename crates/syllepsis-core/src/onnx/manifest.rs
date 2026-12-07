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

use crate::onnx::execution_provider::ExecutionProvider;

/// What a model is for. The runtime is identical; the consuming seam differs (embeddings vs LLM).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    fn pinned(repo_path: &str, role: FileRole, sha256: &str, size_bytes: u64) -> ModelFile {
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
        self.files.iter().find(|f| f.role == FileRole::VisionEncoder)
    }

    /// `processor_config.json` (`FileRole::ProcessorConfig`).
    pub fn processor_config_file(&self) -> Option<&ModelFile> {
        self.files
            .iter()
            .find(|f| f.role == FileRole::ProcessorConfig)
    }
}

/// All models the app ships knowledge of. Downloaded lazily on first use; nothing here implies
/// the bytes are present (see [`ModelCache`](super::cache::ModelCache)).
pub fn builtin_manifests() -> Vec<ModelManifest> {
    vec![embeddinggemma_2(), gemma_4_e2b()]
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

/// RAM floor for EmbeddingGemma 2: peak RSS measured in the WU0 spike (S5, CPU) for a
/// default-length (2,048-token) text pass (1.8 GB) plus the vision encoder at the default
/// 280-token budget (0.7 GB), rounded up. Longer budgets cost more: 4 GB at 4,096 tokens.
const EMBEDDINGGEMMA_2_MIN_RAM_MB: u32 = 2_560;
/// Soft-token budgets EmbeddingGemma 2's image processor accepts (its `_SUPPORTED_SOFT_TOKENS`).
const EMBEDDINGGEMMA_2_SOFT_TOKEN_BUDGETS: [usize; 5] = [70, 140, 280, 560, 1120];

/// [EmbeddingGemma 2](https://huggingface.co/onnx-community/embeddinggemma-2-ONNX), int8 (`q8`):
/// 768 native dimensions with Matryoshka truncation to the configured 256, an 8k context, a
/// direct normalized `sentence_embedding` output, and a vision encoder whose per-soft-token
/// features the text graph takes as its `image_features` input, so images and text share one
/// vector space.
///
/// int8 rather than q4 because the WU0 spike measured q4's worst-case cosine to fp32 at 0.972
/// (text) / 0.975 (vision), below the 0.99 adoption bar; int8 measured 0.9999 / 0.990.
fn embeddinggemma_2() -> ModelManifest {
    ModelManifest {
        id: EMBEDDINGGEMMA_ID.to_string(),
        display_name: "EmbeddingGemma 2".to_string(),
        repo: "onnx-community/embeddinggemma-2-ONNX".to_string(),
        revision: "daa72c51243991dfcaf9f9137d2c573d8f7790c0".to_string(),
        kind: ModelKind::Embedding,
        quantization: Quantization::Int8,
        files: vec![
            ModelFile::pinned(
                "onnx/model_quantized.onnx",
                FileRole::Weights,
                "d06edd601f851c633a2519304cbeb8dc6170d7ceb61b436625c17fb9b6e74953",
                495_165,
            ),
            ModelFile::pinned(
                "onnx/model_quantized.onnx_data",
                FileRole::WeightsData,
                "278a7ff1248c3618e4bd11a607fc54f7bdc7778854230f3956d3f86bd9db4f3b",
                313_724_928,
            ),
            ModelFile::pinned(
                "onnx/vision_encoder_quantized.onnx",
                FileRole::VisionEncoder,
                "bb0de2df53a2448a32dc7908a187c168c8afd514d4d6f674f7f46024875fa4e3",
                162_495,
            ),
            ModelFile::pinned(
                "onnx/vision_encoder_quantized.onnx_data",
                FileRole::WeightsData,
                "3dabd69c0a36e9a8771ad82030dde74daa5a0e02b7047a5d3f3382b1137bab89",
                195_228_672,
            ),
            ModelFile::pinned(
                "tokenizer.json",
                FileRole::Tokenizer,
                "4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4",
                32_170_510,
            ),
            ModelFile::pinned(
                "config.json",
                FileRole::Config,
                "8d011bfe08b5e345bbe0b81e5c6fd02c381920b345b986047bc2a33ce7b90d1d",
                5_031,
            ),
            ModelFile::pinned(
                "processor_config.json",
                FileRole::ProcessorConfig,
                "168f6a08522f3ce5dea596d94d003af2fd691742d4f41fe1f9d8cce76bfbf69c",
                1_788,
            ),
        ],
        hidden_size: 768,
        max_context_tokens: 8_192,
        min_ram_mb: EMBEDDINGGEMMA_2_MIN_RAM_MB,
        // Never CoreML: its EP rejects the text graph's zero-row media inputs (every text pass
        // sends `video_features`/`audio_features` with no rows), and the spike measured the
        // vision encoder slower on CoreML than CPU (5.4 s vs 3.3 s at 140 tokens).
        preferred_execution_providers: vec![ExecutionProvider::Cuda, ExecutionProvider::DirectMl],
        pooling: Some(PoolingStrategy::Mean),
        query_instruction: Some("task: search result | query: {query}".to_string()),
        document_instruction: Some("title: {title} | text: {text}".to_string()),
        embedding_output_name: Some("sentence_embedding".to_string()),
        vision: Some(VisionManifestSpec {
            allowed_soft_token_budgets: EMBEDDINGGEMMA_2_SOFT_TOKEN_BUDGETS.to_vec(),
            vision_output_name: "image_features".to_string(),
            image_features_input_name: "image_features".to_string(),
        }),
    }
}

/// [Gemma 4 E2B IT QAT mobile](https://huggingface.co/onnx-community/gemma-4-E2B-it-qat-mobile-ONNX):
/// the bundled local LLM (Phase 3). The text path is a split ORT export: token ids first pass
/// through `embed_tokens_q2f16.onnx`, then embeddings feed `decoder_model_merged_q2f16.onnx`.
/// The mobile QAT export carries per-layer embeddings and uses fp16 activations around its 2-bit
/// decoder weights. Both graphs have external `.onnx_data` files.
///
/// Rollback: to use the general desktop export again, change `repo`, `quantization`,
/// `hidden_size`, and every pinned file/hash/size below together to the corresponding values from
/// `onnx-community/gemma-4-E2B-it-ONNX` (`*_q4.onnx`). Keeping the stable `id` preserves existing
/// book configs; changed file names make the cache re-download the selected variant.
fn gemma_4_e2b() -> ModelManifest {
    ModelManifest {
        id: BUNDLED_LLM_ID.to_string(),
        display_name: "Gemma 4 E2B".to_string(),
        repo: "onnx-community/gemma-4-E2B-it-qat-mobile-ONNX".to_string(),
        revision: "main".to_string(),
        kind: ModelKind::Llm,
        quantization: Quantization::Q2F16,
        files: vec![
            ModelFile::pinned(
                "onnx/embed_tokens_q2f16.onnx",
                FileRole::TokenEmbeddings,
                "ee1b97a04187ba19a23a8ca1761bcd5f241e37ef9ed29ccedb4c1f15e54ec114",
                5_491,
            ),
            ModelFile::pinned(
                "onnx/embed_tokens_q2f16.onnx_data",
                FileRole::WeightsData,
                "a4e548ba02cabd151b9aea983c0338d8ce80b34b00a02a17a3fff50509f03076",
                1_296_564_224,
            ),
            ModelFile::pinned(
                "onnx/decoder_model_merged_q2f16.onnx",
                FileRole::Decoder,
                "c0e72ee12b6715bc968621a09ee695e232f6e5f1190f4fae6d02ba2c5319ddee",
                807_184,
            ),
            ModelFile::pinned(
                "onnx/decoder_model_merged_q2f16.onnx_data",
                FileRole::WeightsData,
                "9b9e8d541335ccdd0226c697882a84a1cb77ac2726ce097e5847589b1e632bcc",
                994_621_440,
            ),
            ModelFile::pinned(
                "tokenizer.json",
                FileRole::Tokenizer,
                "cc8d3a0ce36466ccc1278bf987df5f71db1719b9ca6b4118264f45cb627bfe0f",
                32_169_626,
            ),
            ModelFile::pinned(
                "tokenizer_config.json",
                FileRole::TokenizerConfig,
                "68e2ea668d2b18a3c9b2868cccc1911e3c3b432c8f786557b17f164b346d9667",
                2_095,
            ),
            ModelFile::pinned(
                "config.json",
                FileRole::Config,
                "2387efbdf9d703a03f5e18f5de054eaff7956bb9dbce392bc576e38974f93654",
                6_673,
            ),
            ModelFile::pinned(
                "generation_config.json",
                FileRole::GenerationConfig,
                "fb53f4c64e58896a63472e8eb304397db4a39453e1da0f5d57625ec5a8c1050e",
                209,
            ),
        ],
        hidden_size: 1536,
        max_context_tokens: 8_192,
        min_ram_mb: 3_072,
        preferred_execution_providers: vec![
            ExecutionProvider::CoreMl,
            ExecutionProvider::Cuda,
            ExecutionProvider::DirectMl,
        ],
        pooling: None,
        query_instruction: None,
        document_instruction: None,
        embedding_output_name: None,
        vision: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let m = gemma_4_e2b();
        let yaml = serde_yaml::to_string(&m).unwrap();
        let back: ModelManifest = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(m, back);
    }
}
