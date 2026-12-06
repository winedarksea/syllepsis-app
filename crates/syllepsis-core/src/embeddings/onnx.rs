//! The model-backed [`EmbeddingProvider`]: EmbeddingGemma 300M on ONNX Runtime (`onnx` feature).
//!
//! This is the Phase-2 redefinition — the embedder now rides the *same* ONNX stack as the LLM
//! ([`onnx`](crate::onnx)). It is one forward pass: tokenize, run the graph, pool the hidden
//! states ([`pooling`](super::pooling)), optionally truncate (Matryoshka), normalize. All the
//! numeric shaping lives in the pure, tested [`pooling`](super::pooling) module; what is here is
//! only the runtime plumbing. The model is *asymmetric*, so [`embed`](OnnxEmbedder::embed) embeds
//! a document raw while [`embed_query`](EmbeddingProvider::embed_query) wraps the text in the
//! manifest's retrieval instruction first. When the `onnx` feature is off, the offline
//! [`HashingEmbedder`](super::HashingEmbedder) is the provider and none of this compiles.

use std::borrow::Cow;
use std::sync::Mutex;

use ndarray::Array4;
use ort::session::Session;
use ort::session::SessionInputValue;
use ort::value::{Outlet, Tensor};
use serde::Deserialize;

use crate::config::EmbeddingConfig;
use crate::embeddings::input::fit_document_token_ids;
use crate::embeddings::pooling::{format_query, matryoshka_embedding, pool};
use crate::embeddings::provider::{EmbeddingProvider, ProviderInfo};
use crate::embeddings::vector::Embedding;
use crate::error::CoreResult;
use crate::model::Note;
use crate::onnx::cache::ModelCache;
use crate::onnx::manifest::{FileRole, ModelManifest, PoolingStrategy};
use crate::onnx::session::{map_ort_err, ModelSession};
use crate::onnx::tokenizer::ModelTokenizer;
use crate::onnx::RuntimeDiagnostics;

/// A manifest-described ONNX embedder behind the embedding seam.
pub struct OnnxEmbedder {
    // `Session::run` needs `&mut`, but the seam is `&self`; the Mutex makes the provider usable
    // behind a shared `Box<dyn EmbeddingProvider>` while keeping inference serialized per session.
    session: Mutex<Session>,
    tokenizer: ModelTokenizer,
    input_ids_input_name: String,
    attention_mask_input_name: String,
    position_ids_input_name: Option<String>,
    token_type_ids_input_name: Option<String>,
    cache_position_input_name: Option<String>,
    past_input_names: Vec<(String, String)>,
    cache_config: Option<EmbeddingCacheConfig>,
    pooling: PoolingStrategy,
    /// Instruction template for the query side of an asymmetric model; `None` ⇒ symmetric.
    query_instruction: Option<String>,
    document_instruction: Option<String>,
    embedding_output_name: Option<String>,
    max_context_tokens: usize,
    /// Passages per forward pass in [`embed_passages`](EmbeddingProvider::embed_passages).
    passage_batch_size: usize,
    /// The model's native output width.
    native_dim: usize,
    /// Matryoshka truncation target (`< native_dim`), or `None` to keep the full vector.
    target_dim: Option<usize>,
    name: String,
    diagnostics: RuntimeDiagnostics,
}

impl OnnxEmbedder {
    /// Load an embedder from already-cached model files. Performs a tiny warm-up inference so a
    /// broken model or shape mismatch fails here, at load, rather than silently as a zero vector
    /// on the first real query.
    pub fn load(
        cache: &ModelCache,
        manifest: &ModelManifest,
        cfg: &EmbeddingConfig,
    ) -> CoreResult<OnnxEmbedder> {
        let weights = manifest
            .weights_file()
            .ok_or_else(|| crate::error::CoreError::Model("manifest has no weights".into()))?;
        let tok_file = manifest
            .tokenizer_file()
            .ok_or_else(|| crate::error::CoreError::Model("manifest has no tokenizer".into()))?;
        let config_file = manifest.files.iter().find(|f| f.role == FileRole::Config);

        let loaded = ModelSession::load(&cache.file_path(manifest, weights), manifest)?;
        let input_names = outlet_names(loaded.session.inputs());
        let tokenizer = ModelTokenizer::from_file(&cache.file_path(manifest, tok_file))?;
        let past_input_names = available_cache_names(
            &input_names,
            &["past_key_values.{i}.key"],
            &["past_key_values.{i}.value"],
        );
        let cache_config = if past_input_names.is_empty() {
            None
        } else {
            let config_file = config_file.ok_or_else(|| {
                crate::error::CoreError::Model(
                    "embedder graph has cache inputs but manifest has no config.json".into(),
                )
            })?;
            let config_text = std::fs::read_to_string(cache.file_path(manifest, config_file))?;
            Some(parse_embedding_cache_config(&config_text)?)
        };

        let target_dim = cfg
            .matryoshka_dims
            .filter(|&d| d > 0 && d < manifest.hidden_size);

        let embedder = OnnxEmbedder {
            session: Mutex::new(loaded.session),
            tokenizer,
            input_ids_input_name: required_name(
                &input_names,
                &["input_ids"],
                "embedder input ids",
            )?,
            attention_mask_input_name: required_name(
                &input_names,
                &["attention_mask"],
                "embedder attention mask",
            )?,
            position_ids_input_name: optional_name(&input_names, &["position_ids"]),
            token_type_ids_input_name: optional_name(&input_names, &["token_type_ids"]),
            cache_position_input_name: optional_name(&input_names, &["cache_position"]),
            past_input_names,
            cache_config,
            pooling: manifest.pooling.unwrap_or(PoolingStrategy::LastToken),
            query_instruction: manifest.query_instruction.clone(),
            document_instruction: manifest.document_instruction.clone(),
            embedding_output_name: manifest.embedding_output_name.clone(),
            max_context_tokens: manifest.max_context_tokens,
            passage_batch_size: cfg.passages.passage_batch_size.max(1),
            native_dim: manifest.hidden_size,
            target_dim,
            name: manifest.id.clone(),
            diagnostics: loaded.diagnostics,
        };
        // Warm-up: surface load-time failures immediately.
        embedder.run(&format!("{} warmup", manifest.id))?;
        Ok(embedder)
    }

    /// Where and how this model is running, for the Diagnostics view.
    pub fn diagnostics(&self) -> &RuntimeDiagnostics {
        &self.diagnostics
    }

    /// Tokenize, run the graph, pool, truncate, normalize. Empty input ⇒ a zero vector.
    fn run(&self, text: &str) -> CoreResult<Embedding> {
        let mut ids = self.tokenizer.encode(text, true)?;
        ids.truncate(self.max_context_tokens);
        self.run_ids(ids)
    }

    fn run_ids(&self, ids: Vec<i64>) -> CoreResult<Embedding> {
        let mut vectors = self.run_id_batch(vec![ids])?;
        Ok(vectors.pop().expect("one vector per sequence"))
    }

    /// Run several token sequences of one length in a single forward pass. Equal lengths are
    /// required, not padded: the EmbeddingGemma export lets padding leak into the real tokens'
    /// hidden states despite a zeroed attention mask (measured ~1e-2 per component), while an
    /// unpadded batch matches running each row alone exactly. An empty sequence yields a zero
    /// vector and is not sent.
    fn run_id_batch(&self, sequences: Vec<Vec<i64>>) -> CoreResult<Vec<Embedding>> {
        let mut vectors = vec![Embedding::zeros(self.dimensions()); sequences.len()];
        let runnable: Vec<usize> = (0..sequences.len())
            .filter(|index| !sequences[*index].is_empty())
            .collect();
        if runnable.is_empty() {
            return Ok(vectors);
        }
        let batch = runnable.len();
        let seq = sequences[runnable[0]].len();
        if runnable.iter().any(|index| sequences[*index].len() != seq) {
            return Err(crate::error::CoreError::Model(
                "an embedding batch must hold token sequences of one length".into(),
            ));
        }
        let shape = vec![batch as i64, seq as i64];
        let ids: Vec<i64> = runnable
            .iter()
            .flat_map(|index| sequences[*index].iter().copied())
            .collect();
        let mask = vec![1_i64; batch * seq];
        let positions: Vec<i64> = (0..batch)
            .flat_map(|_| (0..seq).map(|position| position as i64))
            .collect();

        let input_ids = Tensor::from_array((shape.clone(), ids)).map_err(map_ort_err)?;
        let attention = Tensor::from_array((shape.clone(), mask.clone())).map_err(map_ort_err)?;
        let mut inputs: Vec<(Cow<str>, SessionInputValue)> = vec![
            (self.input_ids_input_name.clone().into(), input_ids.into()),
            (
                self.attention_mask_input_name.clone().into(),
                attention.into(),
            ),
        ];
        if let Some(name) = &self.position_ids_input_name {
            inputs.push((
                name.clone().into(),
                Tensor::from_array((shape.clone(), positions))
                    .map_err(map_ort_err)?
                    .into(),
            ));
        }
        if let Some(name) = &self.token_type_ids_input_name {
            inputs.push((
                name.clone().into(),
                Tensor::from_array((shape.clone(), vec![0_i64; batch * seq]))
                    .map_err(map_ort_err)?
                    .into(),
            ));
        }
        if let Some(name) = &self.cache_position_input_name {
            let cache_positions: Vec<i64> = (0..seq).map(|position| position as i64).collect();
            inputs.push((
                name.clone().into(),
                Tensor::from_array((vec![seq as i64], cache_positions))
                    .map_err(map_ort_err)?
                    .into(),
            ));
        }
        if let Some(cache_config) = &self.cache_config {
            for (key_name, value_name) in &self.past_input_names {
                let empty_cache = Array4::<f32>::zeros((
                    batch,
                    cache_config.num_key_value_heads,
                    0,
                    cache_config.head_dim(),
                ));
                inputs.push((
                    key_name.clone().into(),
                    Tensor::from_array(empty_cache.clone())
                        .map_err(map_ort_err)?
                        .into(),
                ));
                inputs.push((
                    value_name.clone().into(),
                    Tensor::from_array(empty_cache).map_err(map_ort_err)?.into(),
                ));
            }
        }

        let mut session = self.session.lock().expect("embedding session poisoned");
        let outputs = session.run(inputs).map_err(map_ort_err)?;

        let output = self
            .embedding_output_name
            .as_ref()
            .and_then(|name| outputs.get(name))
            .unwrap_or(&outputs[0]);
        let (shape, data) = output.try_extract_tensor::<f32>().map_err(map_ort_err)?;
        let sentence_vectors =
            shape.len() == 2 && shape[0] as usize == batch && shape[1] as usize == self.native_dim;
        let hidden_size = shape.last().copied().unwrap_or(0) as usize;
        let row_width = if sentence_vectors {
            self.native_dim
        } else {
            seq * hidden_size
        };
        if row_width == 0 || data.len() != batch * row_width {
            return Err(crate::error::CoreError::Model(format!(
                "embedder output shape {shape:?} does not match a batch of {batch}"
            )));
        }
        for (row, index) in runnable.iter().enumerate() {
            let row_data = &data[row * row_width..(row + 1) * row_width];
            vectors[*index] = if sentence_vectors {
                matryoshka_embedding(row_data.to_vec(), self.target_dim)
            } else {
                let row_mask = &mask[row * seq..(row + 1) * seq];
                let pooled = pool(self.pooling, row_data, seq, hidden_size, row_mask);
                if pooled.is_empty() {
                    Embedding::zeros(self.dimensions())
                } else {
                    matryoshka_embedding(pooled, self.target_dim)
                }
            };
        }
        Ok(vectors)
    }

    fn document_ids(&self, title: &str, text: &str, head_tail: bool) -> CoreResult<Vec<i64>> {
        let title = if title.trim().is_empty() {
            "none"
        } else {
            title
        };
        let template = self.document_instruction.as_deref().unwrap_or("{text}");
        let prefix = template.replace("{title}", title).replace("{text}", "");
        let prefix_ids = self.tokenizer.encode(&prefix, true)?;
        let text_ids = self.tokenizer.encode(text, false)?;
        Ok(fit_document_token_ids(
            prefix_ids,
            &text_ids,
            self.max_context_tokens,
            head_tail,
        ))
    }
}

fn outlet_names(outlets: &[Outlet]) -> Vec<String> {
    outlets
        .iter()
        .map(|outlet| outlet.name().to_string())
        .collect()
}

#[derive(Debug, Clone, Deserialize)]
struct EmbeddingCacheConfig {
    num_key_value_heads: usize,
    num_attention_heads: usize,
    hidden_size: usize,
    #[serde(default)]
    head_dim: Option<usize>,
}

impl EmbeddingCacheConfig {
    fn head_dim(&self) -> usize {
        self.head_dim
            .unwrap_or_else(|| self.hidden_size / self.num_attention_heads.max(1))
    }
}

fn parse_embedding_cache_config(config_text: &str) -> CoreResult<EmbeddingCacheConfig> {
    serde_json::from_str(config_text)
        .map_err(|e| crate::error::CoreError::Model(format!("config.json parse: {e}")))
}

fn required_name(names: &[String], candidates: &[&str], label: &str) -> CoreResult<String> {
    optional_name(names, candidates).ok_or_else(|| {
        crate::error::CoreError::Model(format!(
            "missing {label}; tried {candidates:?}; available names: {names:?}"
        ))
    })
}

fn optional_name(names: &[String], candidates: &[&str]) -> Option<String> {
    candidates
        .iter()
        .find(|candidate| names.iter().any(|name| name == **candidate))
        .map(|candidate| (*candidate).to_string())
}

fn available_cache_names(
    names: &[String],
    key_patterns: &[&str],
    value_patterns: &[&str],
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for layer in 0.. {
        let key_name = optional_pattern_name(names, key_patterns, layer);
        let value_name = optional_pattern_name(names, value_patterns, layer);
        match (key_name, value_name) {
            (Some(key_name), Some(value_name)) => out.push((key_name, value_name)),
            (None, None) => break,
            _ => break,
        }
    }
    out
}

fn optional_pattern_name(names: &[String], patterns: &[&str], layer: usize) -> Option<String> {
    let candidates: Vec<String> = patterns
        .iter()
        .map(|pattern| pattern.replace("{i}", &layer.to_string()))
        .collect();
    candidates
        .into_iter()
        .find(|candidate| names.iter().any(|name| name == candidate))
}

impl EmbeddingProvider for OnnxEmbedder {
    fn dimensions(&self) -> usize {
        self.target_dim.unwrap_or(self.native_dim)
    }

    fn embed(&self, text: &str) -> Embedding {
        // The seam is infallible; load-time warm-up makes runtime failure unlikely, and a zero
        // vector is the established "no signal" value (never a panic in a ranking path).
        self.run(text)
            .unwrap_or_else(|_| Embedding::zeros(self.dimensions()))
    }

    fn embed_query(&self, text: &str) -> Embedding {
        self.try_embed_query(text)
            .unwrap_or_else(|_| Embedding::zeros(self.dimensions()))
    }

    fn try_embed_query(&self, text: &str) -> CoreResult<Embedding> {
        match &self.query_instruction {
            Some(instruction) => self.run(&format_query(instruction, text)),
            None => self.run(text),
        }
    }

    fn embed_note_fields(&self, note: &Note) -> CoreResult<(Option<Embedding>, Option<Embedding>)> {
        Ok((self.embed_note_summary(note)?, self.embed_full_note(note)?))
    }

    fn embed_note_summary(&self, note: &Note) -> CoreResult<Option<Embedding>> {
        let summary = if note.summary.trim().is_empty() {
            None
        } else {
            Some(self.run_ids(self.document_ids(&note.title, &note.summary, false)?)?)
        };
        Ok(summary)
    }

    fn embed_full_note(&self, note: &Note) -> CoreResult<Option<Embedding>> {
        let content = if note.body.trim().is_empty() {
            &note.summary
        } else {
            &note.body
        };
        let full_note = if note.title.trim().is_empty() && content.trim().is_empty() {
            None
        } else {
            Some(self.run_ids(self.document_ids(&note.title, content, true)?)?)
        };
        Ok(full_note)
    }

    /// Passages are tokenized as untitled documents and grouped by exact token length (see
    /// [`run_id_batch`](Self::run_id_batch) for why there is no padding), up to
    /// `passage_batch_size` per pass, and returned in input order.
    fn embed_passages(&self, passages: &[&str]) -> CoreResult<Vec<Embedding>> {
        let mut tokenized: Vec<(usize, Vec<i64>)> = passages
            .iter()
            .enumerate()
            .map(|(index, text)| Ok((index, self.document_ids("", text, true)?)))
            .collect::<CoreResult<_>>()?;
        tokenized.sort_by_key(|(_, ids)| ids.len());
        let mut vectors = vec![Embedding::zeros(self.dimensions()); passages.len()];
        let equal_length_batches = tokenized
            .chunk_by(|(_, left), (_, right)| left.len() == right.len())
            .flat_map(|same_length| same_length.chunks(self.passage_batch_size));
        for batch in equal_length_batches {
            let embedded = self.run_id_batch(batch.iter().map(|(_, ids)| ids.clone()).collect())?;
            for ((index, _), vector) in batch.iter().zip(embedded) {
                vectors[*index] = vector;
            }
        }
        Ok(vectors)
    }
}

impl ProviderInfo for OnnxEmbedder {
    fn name(&self) -> &str {
        &self.name
    }
}
