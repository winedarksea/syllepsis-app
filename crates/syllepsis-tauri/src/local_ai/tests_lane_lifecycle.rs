//! Lane start-up and idle-unload behaviour: a panicking runner factory must not leave callers
//! blocked, and unloading a model must not hold the worker state lock.

use std::sync::mpsc::{Receiver, Sender};

use super::runners::{EmbeddingLaneRunner, LlmLaneRunner, NoteEmbedOutcome};
use super::*;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal};

const TEST_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a `status()` call may take while a lane is busy unloading; it only needs the lock.
const STATUS_RESPONSE_DEADLINE: Duration = Duration::from_secs(2);

struct NeverUsedLlmRunner;

impl LlmLaneRunner for NeverUsedLlmRunner {
    fn run_llm(&mut self, _job: &LlmJob) -> Result<Proposal, String> {
        Err("not used".into())
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

struct IdleEmbeddingRunner;

impl EmbeddingLaneRunner for IdleEmbeddingRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

/// Reports a loaded model until unloaded; unloading signals `unload_started` and then blocks on
/// `unload_gate`, standing in for dropping multi-GB decoder weights.
struct SlowUnloadLlmRunner {
    model_loaded: bool,
    unload_started: Sender<()>,
    unload_gate: Receiver<()>,
}

impl LlmLaneRunner for SlowUnloadLlmRunner {
    fn run_llm(&mut self, _job: &LlmJob) -> Result<Proposal, String> {
        Err("not used".into())
    }
    fn has_loaded_model(&self) -> bool {
        self.model_loaded
    }
    fn unload_model(&mut self) {
        let _ = self.unload_started.send(());
        let _ = self.unload_gate.recv_timeout(TEST_TIMEOUT);
        self.model_loaded = false;
    }
}

fn submit_llm_on_thread(worker: &LocalAiWorker) -> Receiver<Result<Proposal, String>> {
    let (result_tx, result_rx) = mpsc::channel();
    let submitting_worker = worker.clone();
    std::thread::spawn(move || {
        let result = submitting_worker.submit_llm_path(
            PathBuf::from("/nonexistent/book"),
            PathBuf::from("/nonexistent/models"),
            "note".into(),
            LlmTask::Grammar,
            None,
            LlmTaskOptions::default(),
            TEST_TIMEOUT,
            None,
        );
        let _ = result_tx.send(result);
    });
    result_rx
}

#[test]
fn panicking_generation_runner_factory_fails_submissions_instead_of_blocking() {
    let worker = LocalAiWorker::with_runners(
        || -> NeverUsedLlmRunner { panic!("model constructor exploded") },
        || IdleEmbeddingRunner,
        LocalAiWorkerTimings::default(),
    );

    let result = submit_llm_on_thread(&worker)
        .recv_timeout(TEST_TIMEOUT)
        .expect("submit_llm_path blocked after the runner factory panicked");

    assert!(result.is_err());
    let after_death = submit_llm_on_thread(&worker)
        .recv_timeout(TEST_TIMEOUT)
        .expect("later submission blocked");
    assert_eq!(after_death.unwrap_err(), Lane::Generation.stopped_message());
}

#[test]
fn panicking_embedding_runner_factory_fails_queries_instead_of_blocking() {
    let worker = LocalAiWorker::with_runners(
        || NeverUsedLlmRunner,
        || -> IdleEmbeddingRunner { panic!("embedder constructor exploded") },
        LocalAiWorkerTimings::default(),
    );
    let (result_tx, result_rx) = mpsc::channel();
    let querying_worker = worker.clone();
    std::thread::spawn(move || {
        let result = querying_worker.submit_query_for_roots(
            PathBuf::from("/nonexistent/book"),
            PathBuf::from("/nonexistent/models"),
            "query".into(),
        );
        let _ = result_tx.send(result);
    });

    let result = result_rx
        .recv_timeout(TEST_TIMEOUT)
        .expect("submit_query blocked after the runner factory panicked");
    assert!(result.is_err());
}

#[test]
fn idle_unload_does_not_hold_the_worker_state_lock() {
    let (unload_started_tx, unload_started_rx) = mpsc::channel();
    let (unload_gate_tx, unload_gate_rx) = mpsc::channel();
    let worker = LocalAiWorker::with_runners(
        move || SlowUnloadLlmRunner {
            model_loaded: true,
            unload_started: unload_started_tx,
            unload_gate: unload_gate_rx,
        },
        || IdleEmbeddingRunner,
        LocalAiWorkerTimings::default(),
    );
    worker
        .update_policy(LocalAiDevicePolicy {
            model_idle_unload_seconds: 0,
            ..LocalAiDevicePolicy::default()
        })
        .unwrap();
    unload_started_rx
        .recv_timeout(TEST_TIMEOUT)
        .expect("idle unload never started");

    let (status_tx, status_rx) = mpsc::channel();
    let polling_worker = worker.clone();
    std::thread::spawn(move || {
        let _ = status_tx.send(polling_worker.status());
    });
    let status_answered = status_rx.recv_timeout(STATUS_RESPONSE_DEADLINE).is_ok();
    unload_gate_tx.send(()).unwrap();

    assert!(
        status_answered,
        "status() blocked while the generation lane was unloading its model"
    );
}

/// Reports each request to forget cached query embeddings.
struct QueryCacheClearRecordingRunner {
    cleared: Sender<()>,
}

impl EmbeddingLaneRunner for QueryCacheClearRecordingRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
    fn clear_query_embedding_cache(&mut self) {
        let _ = self.cleared.send(());
    }
}

#[test]
fn clearing_query_embeddings_reaches_an_idle_embedding_lane() {
    let (cleared_tx, cleared_rx) = mpsc::channel();
    let worker = LocalAiWorker::with_runners(
        || NeverUsedLlmRunner,
        move || QueryCacheClearRecordingRunner {
            cleared: cleared_tx,
        },
        LocalAiWorkerTimings::default(),
    );
    worker.clear_query_embedding_cache();
    cleared_rx
        .recv_timeout(TEST_TIMEOUT)
        .expect("the embedding lane never cleared its query embeddings");
}

/// Reports each warm-up job it runs.
struct WarmUpRecordingRunner {
    warmed_up: Sender<()>,
}

impl EmbeddingLaneRunner for WarmUpRecordingRunner {
    fn embed_query(&mut self, job: &QueryJob) -> Result<Embedding, String> {
        if matches!(job.purpose, QueryJobPurpose::WarmUpEmbedder) {
            let _ = self.warmed_up.send(());
        }
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

#[test]
fn a_warm_up_request_runs_on_the_embedding_lane_without_a_waiting_caller() {
    // Without the ONNX runtime a warm-up is a no-op and queues nothing.
    if !syllepsis_core::onnx::ONNX_RUNTIME_COMPILED {
        return;
    }
    let (warmed_up_tx, warmed_up_rx) = mpsc::channel();
    let worker = LocalAiWorker::with_runners(
        || NeverUsedLlmRunner,
        move || WarmUpRecordingRunner {
            warmed_up: warmed_up_tx,
        },
        LocalAiWorkerTimings::default(),
    );
    worker
        .request_query_embedder_warm_up(
            PathBuf::from("/nonexistent/book"),
            PathBuf::from("/nonexistent/models"),
        )
        .unwrap();
    warmed_up_rx
        .recv_timeout(TEST_TIMEOUT)
        .expect("the embedding lane never ran the warm-up");
}

/// Holds the lane inside its first query job until the test lets go, so later jobs stay queued.
struct GatedQueryRunner {
    query_started: Sender<()>,
    release_query: Receiver<()>,
}

impl EmbeddingLaneRunner for GatedQueryRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        let _ = self.query_started.send(());
        let _ = self.release_query.recv_timeout(TEST_TIMEOUT);
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

#[test]
fn warm_ups_dedupe_per_book_and_a_cache_clear_drops_the_queued_ones() {
    // Without the ONNX runtime a warm-up is a no-op and queues nothing.
    if !syllepsis_core::onnx::ONNX_RUNTIME_COMPILED {
        return;
    }
    let (query_started_tx, query_started_rx) = mpsc::channel();
    let (release_query_tx, release_query_rx) = mpsc::channel();
    let worker = LocalAiWorker::with_runners(
        || NeverUsedLlmRunner,
        move || GatedQueryRunner {
            query_started: query_started_tx,
            release_query: release_query_rx,
        },
        LocalAiWorkerTimings::default(),
    );
    let models_root = PathBuf::from("/nonexistent/models");
    let first_book = PathBuf::from("/nonexistent/first-book");
    let second_book = PathBuf::from("/nonexistent/second-book");
    let warm_up = |book_root: &PathBuf| {
        worker
            .request_query_embedder_warm_up(book_root.clone(), models_root.clone())
            .unwrap()
    };

    warm_up(&first_book);
    query_started_rx
        .recv_timeout(TEST_TIMEOUT)
        .expect("the embedding lane never started the first warm-up");
    warm_up(&first_book);
    warm_up(&second_book);
    warm_up(&first_book);
    assert_eq!(worker.status().pending_query_jobs, 2);

    worker.clear_query_embedding_cache();
    assert_eq!(worker.status().pending_query_jobs, 0);
    release_query_tx.send(()).unwrap();
}

/// Answers every query job as if no embedder were downloaded.
struct ModelNotDownloadedRunner;

impl EmbeddingLaneRunner for ModelNotDownloadedRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        Err("embedding model not downloaded".into())
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

#[test]
fn a_warm_up_without_a_downloaded_model_records_no_failure_but_a_search_does() {
    if !syllepsis_core::onnx::ONNX_RUNTIME_COMPILED {
        return;
    }
    let worker = LocalAiWorker::with_runners(
        || NeverUsedLlmRunner,
        || ModelNotDownloadedRunner,
        LocalAiWorkerTimings::default(),
    );
    let book_root = PathBuf::from("/nonexistent/book");
    let models_root = PathBuf::from("/nonexistent/models");
    worker
        .request_query_embedder_warm_up(book_root.clone(), models_root.clone())
        .unwrap();
    // The query queue is FIFO, so the search's answer means the warm-up already ran.
    let search_error = worker
        .submit_query_for_roots(book_root, models_root, "query".into())
        .unwrap_err();
    assert!(search_error.contains("not downloaded"));
    // The lane records a failure after answering, so wait for the search's; the warm-up ran
    // first, so any failure of its own would already be there too.
    let deadline = Instant::now() + TEST_TIMEOUT;
    let failures = loop {
        let failures = worker.status().recent_failures;
        if !failures.is_empty() || Instant::now() > deadline {
            break failures;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(failures.len(), 1, "{failures:?}");
}
