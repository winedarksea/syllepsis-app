//! The model-backed [`EmbeddingProvider`]: EmbeddingGemma 2 on ONNX Runtime (`onnx` feature).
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

use ort::session::Session;
use ort::session::SessionInputValue;
use ort::value::Tensor;

use crate::config::{EmbeddingConfig, ImageEmbeddingConfig};
use crate::embeddings::device_capability::EmbeddingDeviceCapability;
use crate::embeddings::image_input::ImageInput;
use crate::embeddings::input::{fit_document_token_ids, SpecialTokenLayout};
use crate::embeddings::onnx_graph_inputs::{
    available_cache_names, media_feature_inputs, media_feature_tensors, optional_name,
    outlet_names, parse_embedding_cache_config, required_name, EmbeddingCacheConfig,
};
use crate::embeddings::onnx_image::ImageEmbeddingPath;
use crate::embeddings::onnx_vision::ImageFeatures;
use crate::embeddings::pooling::{format_query, matryoshka_embedding, pool};
use crate::embeddings::provider::{EmbeddingProvider, ImageEmbeddingOutcome, ProviderInfo};
use crate::embeddings::vector::Embedding;
use crate::error::{CoreError, CoreResult};
use crate::model::Note;
use crate::onnx::cache::ModelCache;
use crate::onnx::manifest::{ModelManifest, PoolingStrategy};
use crate::onnx::session::{map_ort_err, ModelSession};
use crate::onnx::tokenizer::ModelTokenizer;
use crate::onnx::RuntimeDiagnostics;

#[path = "onnx_memory_probe.rs"]
pub mod memory_probe;

/// A manifest-described ONNX embedder behind the embedding seam.
pub struct OnnxEmbedder {
    // `Session::run` needs `&mut`, but the seam is `&self`; the Mutex makes the provider usable
    // behind a shared `Box<dyn EmbeddingProvider>` while keeping inference serialized per session.
    session: Mutex<Session>,
    tokenizer: ModelTokenizer,
    special_tokens: SpecialTokenLayout,
    input_ids_input_name: String,
    attention_mask_input_name: String,
    position_ids_input_name: Option<String>,
    token_type_ids_input_name: Option<String>,
    cache_position_input_name: Option<String>,
    /// Media feature inputs (name, row width) a multimodal text graph requires; text passes send
    /// zero rows.
    media_feature_inputs: Vec<(String, usize)>,
    past_input_names: Vec<(String, String)>,
    cache_config: Option<EmbeddingCacheConfig>,
    pooling: PoolingStrategy,
    /// Instruction template for the query side of an asymmetric model; `None` ⇒ symmetric.
    query_instruction: Option<String>,
    document_instruction: Option<String>,
    embedding_output_name: Option<String>,
    /// The export's context; bounds queries, summaries and passages.
    max_context_tokens: usize,
    /// `min(config budget, context)`; bounds the full-note vector's head and tail.
    max_document_tokens: usize,
    /// Passages per forward pass in [`embed_passages`](EmbeddingProvider::embed_passages).
    passage_batch_size: usize,
    /// The model's native output width.
    native_dim: usize,
    /// Matryoshka truncation target (`< native_dim`), or `None` to keep the full vector.
    target_dim: Option<usize>,
    /// Image support of a multimodal manifest; `None` for a text-only model.
    image_path: Option<ImageEmbeddingPath>,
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
        Self::load_for_device(cache, manifest, cfg, &EmbeddingDeviceCapability::default())
    }

    /// [`Self::load`] with this device's session tuning and vision allowance. Neither changes the
    /// vectors produced, only how large and fast a run is and whether images can be embedded.
    pub fn load_for_device(
        cache: &ModelCache,
        manifest: &ModelManifest,
        cfg: &EmbeddingConfig,
        device_options: &EmbeddingDeviceCapability,
    ) -> CoreResult<OnnxEmbedder> {
        let weights = manifest
            .weights_file()
            .ok_or_else(|| CoreError::Model("manifest has no weights".into()))?;
        let tok_file = manifest
            .tokenizer_file()
            .ok_or_else(|| CoreError::Model("manifest has no tokenizer".into()))?;

        let loaded = ModelSession::load_tuned(
            &cache.file_path(manifest, weights),
            manifest,
            &device_options.session_tuning,
        )?;
        let input_names = outlet_names(loaded.session.inputs());
        let media_feature_inputs = media_feature_inputs(loaded.session.inputs())?;
        let image_path = if device_options.embed_images {
            ImageEmbeddingPath::from_manifest(
                cache,
                manifest,
                &media_feature_inputs,
                &device_options.session_tuning,
            )?
        } else {
            None
        };
        let tokenizer = ModelTokenizer::from_file(&cache.file_path(manifest, tok_file))?;
        let special_tokens = SpecialTokenLayout::from_encodings(
            &tokenizer.encode("frame probe", true)?,
            &tokenizer.encode("frame probe", false)?,
        )?;
        let past_input_names = available_cache_names(
            &input_names,
            &["past_key_values.{i}.key"],
            &["past_key_values.{i}.value"],
        );
        let cache_config = if past_input_names.is_empty() {
            None
        } else {
            let config_file = manifest.config_file().ok_or_else(|| {
                CoreError::Model(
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
            special_tokens,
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
            media_feature_inputs,
            past_input_names,
            cache_config,
            pooling: manifest.pooling.unwrap_or(PoolingStrategy::LastToken),
            query_instruction: manifest.query_instruction.clone(),
            document_instruction: manifest.document_instruction.clone(),
            embedding_output_name: manifest.embedding_output_name.clone(),
            max_context_tokens: manifest.max_context_tokens,
            max_document_tokens: cfg.max_document_tokens.min(manifest.max_context_tokens),
            passage_batch_size: cfg.passages.passage_batch_size.max(1),
            native_dim: manifest.hidden_size,
            target_dim,
            image_path,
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

    /// Tokenize, run the graph, pool, truncate, normalize. An over-long input keeps its head and
    /// its closing special tokens.
    fn run(&self, text: &str) -> CoreResult<Embedding> {
        let ids = self.tokenizer.encode(text, true)?;
        if ids.len() <= self.max_context_tokens {
            return self.run_ids(ids);
        }
        let mut inner = self.tokenizer.encode(text, false)?;
        inner.truncate(self.special_tokens.inner_budget(self.max_context_tokens));
        self.run_ids(self.special_tokens.wrap(&inner))
    }

    fn run_ids(&self, ids: Vec<i64>) -> CoreResult<Embedding> {
        let mut vectors = self.run_id_batch(vec![ids])?;
        Ok(vectors.pop().expect("one vector per sequence"))
    }

    /// Run several token sequences of one length in a single forward pass. Equal lengths are
    /// required, not padded: EmbeddingGemma 300M let padding leak into real tokens' hidden
    /// states. The WU0 spike measured no leak for EmbeddingGemma 2 (padded == solo to 1e-7), so
    /// padded batching is a possible speed-up (TODO.md). An empty sequence yields a zero vector
    /// and is not sent.
    fn run_id_batch(&self, sequences: Vec<Vec<i64>>) -> CoreResult<Vec<Embedding>> {
        let mut vectors = vec![Embedding::zeros(self.dimensions()); sequences.len()];
        let runnable: Vec<usize> = (0..sequences.len())
            .filter(|index| !sequences[*index].is_empty())
            .collect();
        if runnable.is_empty() {
            return Ok(vectors);
        }
        let seq = sequences[runnable[0]].len();
        if runnable.iter().any(|index| sequences[*index].len() != seq) {
            return Err(CoreError::Model(
                "an embedding batch must hold token sequences of one length".into(),
            ));
        }
        let ids: Vec<i64> = runnable
            .iter()
            .flat_map(|index| sequences[*index].iter().copied())
            .collect();
        let pooled = self.run_graph(runnable.len(), seq, ids, None)?;
        for (vector, index) in pooled.into_iter().zip(&runnable) {
            vectors[*index] = vector;
        }
        Ok(vectors)
    }

    /// One forward pass over `batch` unpadded sequences of `seq` tokens. `image_features` fills
    /// the graph's `image_features` input (one row per image placeholder token); every other
    /// media input gets zero rows.
    pub(super) fn run_graph(
        &self,
        batch: usize,
        seq: usize,
        ids: Vec<i64>,
        image_features: Option<ImageFeatures>,
    ) -> CoreResult<Vec<Embedding>> {
        let shape = vec![batch as i64, seq as i64];
        let mask = vec![1_i64; batch * seq];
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
            let positions: Vec<i64> = (0..batch)
                .flat_map(|_| (0..seq).map(|position| position as i64))
                .collect();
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
        let image_input_name = self
            .image_path
            .as_ref()
            .map(|path| path.features_input_name());
        for (name, value) in
            media_feature_tensors(&self.media_feature_inputs, image_input_name, image_features)?
        {
            inputs.push((name.into(), value));
        }
        if let Some(cache_config) = &self.cache_config {
            for (key_name, value_name) in &self.past_input_names {
                inputs.push((key_name.clone().into(), cache_config.empty_cache(batch)?));
                inputs.push((value_name.clone().into(), cache_config.empty_cache(batch)?));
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
            return Err(CoreError::Model(format!(
                "embedder output shape {shape:?} does not match a batch of {batch}"
            )));
        }
        let mut vectors = Vec::with_capacity(batch);
        for row in 0..batch {
            let row_data = &data[row * row_width..(row + 1) * row_width];
            vectors.push(if sentence_vectors {
                matryoshka_embedding(row_data.to_vec(), self.target_dim)
            } else {
                let row_mask = &mask[row * seq..(row + 1) * seq];
                let pooled = pool(self.pooling, row_data, seq, hidden_size, row_mask);
                if pooled.is_empty() {
                    Embedding::zeros(self.dimensions())
                } else {
                    matryoshka_embedding(pooled, self.target_dim)
                }
            });
        }
        Ok(vectors)
    }

    /// Token ids of `title`/`text` in the manifest's document template, at most `max_tokens`.
    /// A document that fits is tokenized in one pass, exactly as the reference does. Only an
    /// over-long one is split: the prompt prefix (its trailing separator moved onto the content,
    /// where a single pass would have merged it) plus the content cut to fit, inside one frame of
    /// special tokens — never a frame per piece, which would put an `<eos>` mid-sequence.
    fn document_ids(
        &self,
        title: &str,
        text: &str,
        max_tokens: usize,
        head_tail: bool,
    ) -> CoreResult<Vec<i64>> {
        let title = if title.trim().is_empty() {
            "none"
        } else {
            title
        };
        let template = self.document_instruction.as_deref().unwrap_or("{text}");
        // Split at `{text}` before filling `{title}`, so a title containing "{text}" stays literal.
        let (before_text, after_text) = template.split_once("{text}").unwrap_or((template, ""));
        let (before_text, after_text) = (
            before_text.replace("{title}", title),
            after_text.replace("{title}", title),
        );
        let whole = format!("{before_text}{text}{after_text}");
        let ids = self.tokenizer.encode(&whole, true)?;
        if ids.len() <= max_tokens {
            return Ok(ids);
        }
        let prefix = format!("{before_text}{after_text}");
        let prefix_without_separator = prefix.trim_end();
        let separator = &prefix[prefix_without_separator.len()..];
        let prefix_ids = self.tokenizer.encode(prefix_without_separator, false)?;
        let content_ids = self
            .tokenizer
            .encode(&format!("{separator}{text}"), false)?;
        Ok(self.special_tokens.wrap(&fit_document_token_ids(
            prefix_ids,
            &content_ids,
            self.special_tokens.inner_budget(max_tokens),
            head_tail,
        )))
    }

    /// The token ids a full-note vector of `title`/`text` is computed from (live tests pin these
    /// against the reference tokenization).
    pub fn full_note_token_ids(&self, title: &str, text: &str) -> CoreResult<Vec<i64>> {
        self.document_ids(title, text, self.max_document_tokens, true)
    }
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
            Some(self.run_ids(self.document_ids(
                &note.title,
                &note.summary,
                self.max_context_tokens,
                false,
            )?)?)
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
            Some(self.run_ids(self.document_ids(
                &note.title,
                content,
                self.max_document_tokens,
                true,
            )?)?)
        };
        Ok(full_note)
    }

    fn embed_image(
        &self,
        image: &ImageInput,
        config: &ImageEmbeddingConfig,
    ) -> CoreResult<ImageEmbeddingOutcome> {
        let Some(image_path) = &self.image_path else {
            return Err(CoreError::Model(format!(
                "embedding model {} does not embed images",
                self.name
            )));
        };
        image_path.embed(image, config, &self.special_tokens, |ids, features| {
            // One `<image>` placeholder per feature row: the graph scatters rows onto them.
            let seq = ids.len();
            let mut vectors = self.run_graph(1, seq, ids, Some(features))?;
            Ok(vectors.pop().expect("one vector per sequence"))
        })
    }

    /// Passages are tokenized as untitled documents and grouped by exact token length (see
    /// [`run_id_batch`](Self::run_id_batch) for why there is no padding), up to
    /// `passage_batch_size` per pass, and returned in input order.
    fn embed_passages(&self, passages: &[&str]) -> CoreResult<Vec<Embedding>> {
        let mut tokenized: Vec<(usize, Vec<i64>)> = passages
            .iter()
            .enumerate()
            .map(|(index, text)| {
                Ok((
                    index,
                    self.document_ids("", text, self.max_context_tokens, true)?,
                ))
            })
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
