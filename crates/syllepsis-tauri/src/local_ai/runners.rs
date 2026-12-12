//! Model execution for each worker lane. Each lane owns its own runner, so the embedder (its
//! text session alone peaks near 1.8 GB on a long note with ORT's defaults; see
//! `builtin_models.rs`) and the multi-GB decoder live in separate slots and never evict each
//! other.

use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use syllepsis_core::app;
use syllepsis_core::config::LlmConfig;
use syllepsis_core::embeddings::{
    generate_note_sidecar_for_device, try_select_embedder_with_capability, Embedding,
    EmbeddingDeviceCapability, EmbeddingProvider,
};
use syllepsis_core::id::NoteId;
use syllepsis_core::llm::{select_llm_provider, LlmService, Proposal};
use syllepsis_core::storage::Book;

use super::query_embedding_cache::QueryEmbeddingCache;
use super::query_warm_up::{warm_up_answer, QueryJobPurpose};
use super::worker_book_cache::{read_job_note, CachedWorkerBook};
use super::{LlmJob, LlmJobPayload, NoteJob, QueryJob};
use crate::pin_session::PinKeySource;

/// Runs generation jobs. Implementations may panic; the lane catches it per job.
pub(super) trait LlmLaneRunner {
    fn run_llm(&mut self, job: &LlmJob) -> Result<Proposal, String>;
    fn has_loaded_model(&self) -> bool;
    fn unload_model(&mut self);
}

/// What a note embedding job did. Only `Embedded` wrote a sidecar worth announcing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoteEmbedOutcome {
    Embedded,
    /// The note is PIN-locked, hidden or excluded (by itself or a category), so it gets no
    /// sidecar; any existing one was removed.
    NotPermitted,
    /// Deleted (or never written) before the job ran.
    NoteNoLongerExists,
}

/// Runs search-query and note-sidecar embedding jobs.
pub(super) trait EmbeddingLaneRunner {
    fn embed_query(&mut self, job: &QueryJob) -> Result<Embedding, String>;
    fn embed_note(&mut self, job: &NoteJob) -> Result<NoteEmbedOutcome, String>;
    fn has_loaded_model(&self) -> bool;
    /// Also forgets cached query embeddings: they are user plaintext tied to the model.
    fn unload_model(&mut self);
    /// Forget cached query embeddings (lock, book close, memory trim) without unloading.
    fn clear_query_embedding_cache(&mut self) {}
}

/// Keyed by book root + serialized config so a config change reloads the model.
struct CachedModel<T> {
    cache_key: String,
    model: T,
}

pub(super) struct OnnxLlmRunner {
    worker_book: CachedWorkerBook,
    cached_llm_service: Option<CachedModel<Box<LlmService>>>,
}

impl OnnxLlmRunner {
    pub(super) fn new(worker_book_generation: Arc<AtomicU64>) -> Self {
        OnnxLlmRunner {
            worker_book: CachedWorkerBook::new(worker_book_generation),
            cached_llm_service: None,
        }
    }
}

impl LlmLaneRunner for OnnxLlmRunner {
    fn run_llm(&mut self, job: &LlmJob) -> Result<Proposal, String> {
        let book = self
            .worker_book
            .book_for(&job.book_root, &job.models_root)?;
        // Prompt overrides are read from the book per call, so editing one must not reload the
        // decoder: leave them out of the key.
        let llm_config_affecting_the_service = LlmConfig {
            prompt_overrides: Default::default(),
            ..book.config.llm.clone()
        };
        let cache_key = format!(
            "{}\n{}",
            book.root.display(),
            serde_json::to_string(&llm_config_affecting_the_service)
                .map_err(|error| error.to_string())?
        );
        if self
            .cached_llm_service
            .as_ref()
            .is_none_or(|cached| cached.cache_key != cache_key)
        {
            // Drop the old decoder before loading a new one so two never sit in memory together.
            self.cached_llm_service = None;
            let provider = select_llm_provider(book.models_root(), &book.config.llm)
                .map_err(|error| error.to_string())?;
            self.cached_llm_service = Some(CachedModel {
                cache_key,
                model: Box::new(LlmService::new(provider, book.config.llm.routing.clone())),
            });
        }
        let service = &self
            .cached_llm_service
            .as_ref()
            .expect("LLM service was cached above")
            .model;
        // Looked up now, at pickup: a session relocked while the job waited refuses a locked note.
        let pin_key_at_pickup = || {
            job.pin_key_source
                .as_ref()
                .and_then(PinKeySource::current_key)
        };
        match &job.payload {
            LlmJobPayload::Stored(note_id) => app::llm::generate_proposal_with_service_and_options(
                book,
                service.as_ref(),
                note_id,
                job.task,
                job.model_override.clone(),
                &job.options,
                pin_key_at_pickup().as_ref(),
            ),
            LlmJobPayload::Unify(merge) => {
                app::llm::unify::unify_input_note(book, merge, pin_key_at_pickup().as_ref())
                    .and_then(|unify_note| {
                        app::llm::generate_proposal_for_note_with_service_and_options(
                            book,
                            service.as_ref(),
                            &unify_note,
                            job.task,
                            job.model_override.clone(),
                            &job.options,
                        )
                    })
            }
            LlmJobPayload::Inline(note) => {
                app::llm::generate_proposal_for_note_with_service_and_options(
                    book,
                    service.as_ref(),
                    note,
                    job.task,
                    job.model_override.clone(),
                    &job.options,
                )
            }
        }
        .map_err(|error| error.to_string())
    }

    fn has_loaded_model(&self) -> bool {
        self.cached_llm_service.is_some()
    }

    fn unload_model(&mut self) {
        self.cached_llm_service = None;
    }
}

pub(super) struct OnnxEmbeddingRunner {
    worker_book: CachedWorkerBook,
    cached_embedder: Option<CachedModel<Box<dyn EmbeddingProvider>>>,
    query_embeddings: QueryEmbeddingCache,
    /// This device's parts and session tuning (from its runtime profile).
    capability: EmbeddingDeviceCapability,
}

impl OnnxEmbeddingRunner {
    pub(super) fn new(
        worker_book_generation: Arc<AtomicU64>,
        capability: EmbeddingDeviceCapability,
        query_embedding_cache_capacity: usize,
    ) -> Self {
        OnnxEmbeddingRunner {
            worker_book: CachedWorkerBook::new(worker_book_generation),
            cached_embedder: None,
            query_embeddings: QueryEmbeddingCache::new(query_embedding_cache_capacity),
            capability,
        }
    }
}

/// Names the embedder `book` needs: a change of book or embedding config reloads the model.
fn embedder_cache_key(book: &Book) -> Result<String, String> {
    Ok(format!(
        "{}\n{}",
        book.root.display(),
        serde_json::to_string(&book.config.embedding).map_err(|error| error.to_string())?
    ))
}

/// The embedder for `book`'s config, reloaded only when the book or its embedding config changed.
/// A free function over the cache slot so it can borrow beside the cached book.
fn embedder_for<'cache>(
    cached_embedder: &'cache mut Option<CachedModel<Box<dyn EmbeddingProvider>>>,
    book: &Book,
    capability: &EmbeddingDeviceCapability,
) -> Result<&'cache dyn EmbeddingProvider, String> {
    let cache_key = embedder_cache_key(book)?;
    if cached_embedder
        .as_ref()
        .is_none_or(|cached| cached.cache_key != cache_key)
    {
        *cached_embedder = None;
        let provider = try_select_embedder_with_capability(
            book.models_root(),
            &book.config.embedding,
            capability,
        )
        .map_err(|error| error.to_string())?;
        *cached_embedder = Some(CachedModel {
            cache_key,
            model: provider,
        });
    }
    Ok(cached_embedder
        .as_ref()
        .expect("embedder was cached above")
        .model
        .as_ref())
}

impl EmbeddingLaneRunner for OnnxEmbeddingRunner {
    fn embed_query(&mut self, job: &QueryJob) -> Result<Embedding, String> {
        let book = self
            .worker_book
            .book_for(&job.book_root, &job.models_root)?;
        let query = match &job.purpose {
            QueryJobPurpose::Embed(query) => query,
            QueryJobPurpose::WarmUpEmbedder => {
                embedder_for(&mut self.cached_embedder, book, &self.capability)?;
                return Ok(warm_up_answer());
            }
        };
        let cache_key = embedder_cache_key(book)?;
        if let Some(embedding) = self.query_embeddings.get(&cache_key, query) {
            return Ok(embedding);
        }
        let embedding = embedder_for(&mut self.cached_embedder, book, &self.capability)?
            .try_embed_query(query)
            .map_err(|error| error.to_string())?;
        self.query_embeddings
            .insert(&cache_key, query.clone(), embedding.clone());
        Ok(embedding)
    }

    fn embed_note(&mut self, job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        let book = self
            .worker_book
            .book_for(&job.book_root, &job.models_root)?;
        let note_id = NoteId::parse(&job.note_id).map_err(|error| error.to_string())?;
        let Some(note) = read_job_note(book, &note_id)? else {
            return Ok(NoteEmbedOutcome::NoteNoLongerExists);
        };
        let provider = embedder_for(&mut self.cached_embedder, book, &self.capability)?;
        match generate_note_sidecar_for_device(book, provider, &note, &self.capability)
            .map_err(|error| error.to_string())?
        {
            Some(_) => Ok(NoteEmbedOutcome::Embedded),
            None => Ok(NoteEmbedOutcome::NotPermitted),
        }
    }

    fn has_loaded_model(&self) -> bool {
        self.cached_embedder.is_some()
    }

    fn unload_model(&mut self) {
        self.cached_embedder = None;
        self.query_embeddings.clear();
    }

    fn clear_query_embedding_cache(&mut self) {
        self.query_embeddings.clear();
    }
}
