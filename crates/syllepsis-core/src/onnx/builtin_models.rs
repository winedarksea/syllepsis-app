//! The built-in model manifests: every pinned file, hash and size the app ships knowledge of.
//! Kept apart from the manifest *types* ([`super::manifest`]) because each entry is long, data-only
//! and changes on a different cadence (a model bump) than the schema.

use crate::onnx::execution_provider::ExecutionProvider;
use crate::onnx::manifest::{
    FileRole, ModelFile, ModelKind, ModelManifest, PoolingStrategy, Quantization,
    VisionManifestSpec, BUNDLED_LLM_ID, EMBEDDINGGEMMA_ID,
};

/// RAM floor for EmbeddingGemma 2: peak RSS measured in the WU0 spike (S5, CPU) for a
/// default-length (2,048-token) text pass (1.8 GB) plus the vision encoder at the default
/// 280-token budget (0.7 GB), rounded up. Longer budgets cost more: 4 GB at 4,096 tokens.
///
/// Kept below what a phone sold as 4 GB reports (about 3.7 GB after the firmware's carve-out) so
/// such phones keep the embedder once a phone runtime ships one.
const EMBEDDINGGEMMA_2_MIN_RAM_MB: u32 = 2_560;
/// Below this EmbeddingGemma 2 runs in the constrained tier: a phone sold as 4 GB (~3.7 GB
/// reported) holds the model only beside a trimmed app, so it embeds while charging and unloads
/// eagerly. Matches the LLM floor: a device that can hold the LLM holds the embedder freely.
const EMBEDDINGGEMMA_2_FULL_TIER_MIN_RAM_MB: u32 = 5_120;
/// RAM floor for Gemma 4 E2B. Total device RAM, not free RAM, so the floor has to leave room for
/// the OS and the app beside the model's ~3 GB working set. A 4 GB phone (~3.7 GB reported) would
/// pass a bare 3 GB floor and then thrash or be killed; 5 GB gates those phones out while 6 GB
/// phones (~5.5 GB reported) and every supported desktop pass.
const GEMMA_4_E2B_MIN_RAM_MB: u32 = 5_120;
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
pub(super) fn embeddinggemma_2() -> ModelManifest {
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
        full_tier_min_ram_mb: Some(EMBEDDINGGEMMA_2_FULL_TIER_MIN_RAM_MB),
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
pub(super) fn gemma_4_e2b() -> ModelManifest {
    ModelManifest {
        id: BUNDLED_LLM_ID.to_string(),
        display_name: "Gemma 4 E2B".to_string(),
        repo: "onnx-community/gemma-4-E2B-it-qat-mobile-ONNX".to_string(),
        // Pinned: every file hash below matches this commit exactly. `main` has since moved on
        // (tokenizer_config.json changed), which would fail hash verification.
        revision: "5cd5514efd375abf2801c856a3936b259cc00133".to_string(),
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
        min_ram_mb: GEMMA_4_E2B_MIN_RAM_MB,
        full_tier_min_ram_mb: None,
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
