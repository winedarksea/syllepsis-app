//! Model execution for each worker lane. Each lane owns its own runner, so the embedder
//! (~200 MB) and the multi-GB decoder live in separate slots and never evict each other.

use std::path::Path;

use syllepsis_core::app;
use syllepsis_core::embeddings::{
    generate_note_sidecar, try_select_embedder, Embedding, EmbeddingProvider,
};
use syllepsis_core::id::NoteId;
use syllepsis_core::llm::{select_llm_provider, LlmService, Proposal};
use syllepsis_core::storage::{Book, NoteStore};

use super::{LlmJob, LlmJobPayload, NoteJob, QueryJob};
use crate::pin_session::PinKeySource;

/// Runs generation jobs. Implementations may panic; the lane catches it per job.
pub(super) trait LlmLaneRunner {
    fn run_llm(&mut self, job: &LlmJob) -> Result<Proposal, String>;
    fn has_loaded_model(&self) -> bool;
    fn unload_model(&mut self);
}

/// Runs search-query and note-sidecar embedding jobs.
pub(super) trait EmbeddingLaneRunner {
    fn embed_query(&mut self, job: &QueryJob) -> Result<Embedding, String>;
    fn embed_note(&mut self, job: &NoteJob) -> Result<(), String>;
    fn has_loaded_model(&self) -> bool;
    fn unload_model(&mut self);
}

/// Keyed by book root + serialized config so a config change reloads the model.
struct CachedModel<T> {
    cache_key: String,
    model: T,
}

#[derive(Default)]
pub(super) struct OnnxLlmRunner {
    cached_llm_service: Option<CachedModel<Box<LlmService>>>,
}

impl LlmLaneRunner for OnnxLlmRunner {
    fn run_llm(&mut self, job: &LlmJob) -> Result<Proposal, String> {
        let book = open_book(&job.book_root, &job.models_root)?;
        let cache_key = format!(
            "{}\n{}",
            book.root.display(),
            serde_json::to_string(&book.config.llm).map_err(|error| error.to_string())?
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
        match &job.payload {
            LlmJobPayload::Stored(note_id) => app::llm::generate_proposal_with_service_and_options(
                &book,
                service.as_ref(),
                note_id,
                job.task,
                job.model_override.clone(),
                &job.options,
                // Looked up now, at pickup: a session relocked while the job waited refuses it.
                job.pin_key_source
                    .as_ref()
                    .and_then(PinKeySource::current_key)
                    .as_ref(),
            ),
            LlmJobPayload::Inline(note) => {
                app::llm::generate_proposal_for_note_with_service_and_options(
                    &book,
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

#[derive(Default)]
pub(super) struct OnnxEmbeddingRunner {
    cached_embedder: Option<CachedModel<Box<dyn EmbeddingProvider>>>,
}

impl OnnxEmbeddingRunner {
    fn embedder_for(&mut self, book: &Book) -> Result<&dyn EmbeddingProvider, String> {
        let cache_key = format!(
            "{}\n{}",
            book.root.display(),
            serde_json::to_string(&book.config.embedding).map_err(|error| error.to_string())?
        );
        if self
            .cached_embedder
            .as_ref()
            .is_none_or(|cached| cached.cache_key != cache_key)
        {
            self.cached_embedder = None;
            let provider = try_select_embedder(book.models_root(), &book.config.embedding)
                .map_err(|error| error.to_string())?;
            self.cached_embedder = Some(CachedModel {
                cache_key,
                model: provider,
            });
        }
        Ok(self
            .cached_embedder
            .as_ref()
            .expect("embedder was cached above")
            .model
            .as_ref())
    }
}

impl EmbeddingLaneRunner for OnnxEmbeddingRunner {
    fn embed_query(&mut self, job: &QueryJob) -> Result<Embedding, String> {
        let book = open_book(&job.book_root, &job.models_root)?;
        self.embedder_for(&book)?
            .try_embed_query(&job.query)
            .map_err(|error| error.to_string())
    }

    fn embed_note(&mut self, job: &NoteJob) -> Result<(), String> {
        let book = open_book(&job.book_root, &job.models_root)?;
        let note = book
            .store
            .read_note(&NoteId::parse(&job.note_id).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        let provider = self.embedder_for(&book)?;
        generate_note_sidecar(&book, provider, &note)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn has_loaded_model(&self) -> bool {
        self.cached_embedder.is_some()
    }

    fn unload_model(&mut self) {
        self.cached_embedder = None;
    }
}

fn open_book(root: &Path, models_root: &Path) -> Result<Book, String> {
    Book::open(root)
        .map(|book| book.with_models_root(models_root))
        .map_err(|error| error.to_string())
}
