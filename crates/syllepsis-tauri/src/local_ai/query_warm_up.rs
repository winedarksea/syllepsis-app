//! Loading the query embedder ahead of the first search (when Search opens), so the first query
//! does not wait seconds for a cold model on a phone. The request rides the query queue: the same
//! free-memory gate refuses it, and the same query idle-unload cap drops the model again if no
//! search follows.

use std::path::PathBuf;
use std::sync::mpsc;

use syllepsis_core::embeddings::Embedding;

use super::lanes::{lock_worker_state, Lane};
use super::{LocalAiWorker, QueryJob};

/// What a query-lane job is for.
pub(super) enum QueryJobPurpose {
    /// Embed this search text.
    Embed(String),
    /// Only load the embedder; answered with an empty embedding nobody reads.
    WarmUpEmbedder,
}

impl LocalAiWorker {
    /// Queue a load of the embedder for this book's config without waiting for it. A warm-up
    /// already queued for the same book and models covers the request.
    pub fn request_query_embedder_warm_up(
        &self,
        book_root: PathBuf,
        models_root: PathBuf,
    ) -> Result<(), String> {
        if !syllepsis_core::onnx::ONNX_RUNTIME_COMPILED {
            return Ok(());
        }
        // Nobody waits for the answer: the receiver is dropped, so the lane's send just fails.
        let (response, _ignored_response) = mpsc::sync_channel(1);
        let mut state = lock_worker_state(&self.shared);
        if !state.embedding_lane_alive {
            return Err(Lane::Embedding.stopped_message());
        }
        let already_queued = state.query_jobs.iter().any(|job| {
            matches!(job.purpose, QueryJobPurpose::WarmUpEmbedder)
                && job.book_root == book_root
                && job.models_root == models_root
        });
        if !already_queued {
            state.query_jobs.push_back(QueryJob {
                book_root,
                models_root,
                purpose: QueryJobPurpose::WarmUpEmbedder,
                response,
            });
        }
        drop(state);
        self.shared.wake.notify_all();
        Ok(())
    }
}

/// The placeholder a warm-up job answers with.
pub(super) fn warm_up_answer() -> Embedding {
    Embedding::new(Vec::new())
}
