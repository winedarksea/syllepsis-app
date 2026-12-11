//! Generation cancel and timeout: a cancel or timeout stops the decode and frees the lane, a job
//! cancelled while queued never runs, and the timeout counts from when the job starts running.

use chrono::Utc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::Sender;

use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmCancellationFlag, LlmTask, Proposal, ProposalStatus};

use super::llm_submission::local_job_timeout_message;
use super::runners::{EmbeddingLaneRunner, LlmLaneRunner, NoteEmbedOutcome};
use super::*;

const TEST_DEADLINE: Duration = Duration::from_secs(10);
const DECODE_STEP: Duration = Duration::from_millis(5);

/// Decodes "tokens" until its job is cancelled, like the ONNX loop checking the flag per step.
/// Jobs for `Grammar` instead finish after `quick_job_duration`.
struct CancellableDecodeRunner {
    started: Sender<LlmTask>,
    runs: Arc<AtomicUsize>,
    quick_job_duration: Duration,
}

impl LlmLaneRunner for CancellableDecodeRunner {
    fn run_llm(&mut self, job: &LlmJob) -> Result<Proposal, String> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let _ = self.started.send(job.task);
        let started = Instant::now();
        loop {
            job.cancellation()
                .check()
                .map_err(|error| error.to_string())?;
            if job.task == LlmTask::Grammar && started.elapsed() >= self.quick_job_duration {
                return Ok(finished_proposal(job.task));
            }
            if started.elapsed() > TEST_DEADLINE {
                return Err("decode never saw the cancel".into());
            }
            std::thread::sleep(DECODE_STEP);
        }
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

struct UnusedEmbeddingRunner;

impl EmbeddingLaneRunner for UnusedEmbeddingRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        Err("unused".into())
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

fn finished_proposal(task: LlmTask) -> Proposal {
    Proposal {
        id: "proposal".into(),
        target: NoteId::generate("note", "Target"),
        task,
        provider: "fake".into(),
        model: "fake".into(),
        live: false,
        content: "generated".into(),
        status: ProposalStatus::Pending,
        created_at: Utc::now(),
        truncated: false,
        base_body_sha256: None,
        base_summary_sha256: None,
    }
}

fn worker(
    quick_job_duration: Duration,
) -> (LocalAiWorker, mpsc::Receiver<LlmTask>, Arc<AtomicUsize>) {
    let (started_tx, started_rx) = mpsc::channel();
    let runs = Arc::new(AtomicUsize::new(0));
    let runner_runs = Arc::clone(&runs);
    let worker = LocalAiWorker::with_runners(
        move || CancellableDecodeRunner {
            started: started_tx,
            runs: runner_runs,
            quick_job_duration,
        },
        || UnusedEmbeddingRunner,
        LocalAiWorkerTimings::default(),
    );
    (worker, started_rx, runs)
}

fn submit_on_thread(
    worker: &LocalAiWorker,
    task: LlmTask,
    cancellation: LlmCancellationFlag,
    timeout: Duration,
) -> mpsc::Receiver<Result<Proposal, String>> {
    let (result_tx, result_rx) = mpsc::channel();
    let submitting_worker = worker.clone();
    std::thread::spawn(move || {
        let options = LlmTaskOptions {
            cancellation,
            ..Default::default()
        };
        let result = submitting_worker.submit_llm_path(
            PathBuf::from("/nonexistent/book"),
            PathBuf::from("/nonexistent/models"),
            "note".into(),
            task,
            None,
            options,
            timeout,
            None,
        );
        let _ = result_tx.send(result);
    });
    result_rx
}

#[test]
fn cancelling_a_running_generation_stops_the_decode_and_frees_the_lane() {
    let (worker, started, _runs) = worker(Duration::ZERO);
    let cancellation = LlmCancellationFlag::new();
    let running = submit_on_thread(
        &worker,
        LlmTask::Rewrite,
        cancellation.clone(),
        TEST_DEADLINE,
    );
    started.recv_timeout(TEST_DEADLINE).unwrap();

    cancellation.cancel();

    let error = running.recv_timeout(TEST_DEADLINE).unwrap().unwrap_err();
    assert!(
        error.contains(syllepsis_core::llm::LLM_GENERATION_CANCELLED_MESSAGE),
        "{error}"
    );
    let next = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        LlmCancellationFlag::new(),
        TEST_DEADLINE,
    );
    assert!(next.recv_timeout(TEST_DEADLINE).unwrap().is_ok());
    assert!(
        worker.status().recent_failures.is_empty(),
        "a cancel is not a lane failure"
    );
}

#[test]
fn a_generation_past_its_timeout_is_stopped_with_a_timeout_error() {
    let (worker, started, _runs) = worker(Duration::ZERO);
    let timeout = Duration::from_millis(100);
    let running = submit_on_thread(
        &worker,
        LlmTask::Rewrite,
        LlmCancellationFlag::new(),
        timeout,
    );
    started.recv_timeout(TEST_DEADLINE).unwrap();

    let error = running.recv_timeout(TEST_DEADLINE).unwrap().unwrap_err();

    assert_eq!(error, local_job_timeout_message(timeout));
    // The decode was cancelled too, so the lane serves the next job.
    let next = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        LlmCancellationFlag::new(),
        TEST_DEADLINE,
    );
    assert!(next.recv_timeout(TEST_DEADLINE).unwrap().is_ok());
}

#[test]
fn a_job_cancelled_while_queued_returns_at_once_and_never_runs() {
    let (worker, started, runs) = worker(Duration::ZERO);
    let blocker_cancellation = LlmCancellationFlag::new();
    let blocker = submit_on_thread(
        &worker,
        LlmTask::Rewrite,
        blocker_cancellation.clone(),
        TEST_DEADLINE,
    );
    started.recv_timeout(TEST_DEADLINE).unwrap();
    let queued_cancellation = LlmCancellationFlag::new();
    let queued = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        queued_cancellation.clone(),
        TEST_DEADLINE,
    );

    queued_cancellation.cancel();

    let error = queued.recv_timeout(TEST_DEADLINE).unwrap().unwrap_err();
    assert_eq!(error, syllepsis_core::llm::LLM_GENERATION_CANCELLED_MESSAGE);
    blocker_cancellation.cancel();
    assert!(blocker.recv_timeout(TEST_DEADLINE).unwrap().is_err());
    // Let the lane drain the skipped job, then check it never reached the runner.
    let after = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        LlmCancellationFlag::new(),
        TEST_DEADLINE,
    );
    assert!(after.recv_timeout(TEST_DEADLINE).unwrap().is_ok());
    assert_eq!(
        runs.load(Ordering::SeqCst),
        2,
        "only the blocker and the last job ran"
    );
}

#[test]
fn the_timeout_counts_from_when_the_job_starts_not_while_it_waits_in_the_queue() {
    let quick_job_duration = Duration::from_millis(150);
    let (worker, started, _runs) = worker(quick_job_duration);
    let timeout = Duration::from_millis(400);
    let first = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        LlmCancellationFlag::new(),
        timeout,
    );
    started.recv_timeout(TEST_DEADLINE).unwrap();
    let second = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        LlmCancellationFlag::new(),
        timeout,
    );
    let third = submit_on_thread(
        &worker,
        LlmTask::Grammar,
        LlmCancellationFlag::new(),
        timeout,
    );

    // Together the three take longer than one timeout, but each runs within it.
    assert!(first.recv_timeout(TEST_DEADLINE).unwrap().is_ok());
    assert!(second.recv_timeout(TEST_DEADLINE).unwrap().is_ok());
    assert!(third.recv_timeout(TEST_DEADLINE).unwrap().is_ok());
}
