//! Lane behavior with fake runners: panics, lane death, query lane independence, and waits.

use chrono::Utc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use syllepsis_core::llm::ProposalStatus;

use super::lanes::embedding_lane_wait;
use super::runners::{EmbeddingLaneRunner, LlmLaneRunner, NoteEmbedOutcome};
use super::*;
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::{LlmTask, Proposal};

const TEST_TIMEOUT: Duration = Duration::from_secs(10);

fn proposal_for(task: LlmTask) -> Proposal {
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

/// Panics on `Summarize`; optionally waits on a gate first and panics again when unloading
/// (unloading runs outside `catch_unwind`, so that kills the lane thread).
struct FakeLlmRunner {
    started: Option<Sender<()>>,
    gate: Option<Receiver<()>>,
    panic_on_unload: bool,
}

impl LlmLaneRunner for FakeLlmRunner {
    fn run_llm(&mut self, job: &LlmJob) -> Result<Proposal, String> {
        if let Some(started) = &self.started {
            let _ = started.send(());
        }
        if let Some(gate) = &self.gate {
            let _ = gate.recv_timeout(TEST_TIMEOUT);
        }
        if job.task == LlmTask::Summarize {
            panic!("decoder exploded");
        }
        Ok(proposal_for(job.task))
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {
        if self.panic_on_unload {
            panic!("unload exploded");
        }
    }
}

#[derive(Default)]
struct FakeEmbeddingRunner {
    loop_wakeups: Arc<AtomicUsize>,
}

impl EmbeddingLaneRunner for FakeEmbeddingRunner {
    fn embed_query(&mut self, job: &QueryJob) -> Result<Embedding, String> {
        if matches!(&job.purpose, QueryJobPurpose::Embed(query) if query == "panic") {
            panic!("embedder exploded");
        }
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, _job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(NoteEmbedOutcome::Embedded)
    }
    fn has_loaded_model(&self) -> bool {
        // Called once per pass of the idle wait loop: counts wake-ups.
        self.loop_wakeups.fetch_add(1, Ordering::SeqCst);
        false
    }
    fn unload_model(&mut self) {}
}

fn idle_llm_runner() -> FakeLlmRunner {
    FakeLlmRunner {
        started: None,
        gate: None,
        panic_on_unload: false,
    }
}

fn worker_with(llm_runner: FakeLlmRunner, embedding_runner: FakeEmbeddingRunner) -> LocalAiWorker {
    LocalAiWorker::with_runners(
        move || llm_runner,
        move || embedding_runner,
        LocalAiWorkerTimings::default(),
    )
}

fn test_book() -> (tempfile::TempDir, Book) {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Lanes")
        .unwrap()
        .with_models_root(directory.path().join("models"));
    (directory, book)
}

/// Queries through the same roots-based path the search commands use.
fn submit_book_query(
    worker: &LocalAiWorker,
    book: &Book,
    query: String,
) -> Result<Embedding, String> {
    let models_root = book
        .models_root()
        .expect("test book has a models root")
        .to_path_buf();
    worker.submit_query_for_roots(book.root.clone(), models_root, query)
}

fn submit_llm(worker: &LocalAiWorker, task: LlmTask) -> Result<Proposal, String> {
    worker.submit_llm_path(
        PathBuf::from("/nonexistent/book"),
        PathBuf::from("/nonexistent/models"),
        "note".into(),
        task,
        None,
        LlmTaskOptions::default(),
        TEST_TIMEOUT,
        None,
    )
}

#[test]
fn generation_lane_survives_a_panicking_job_and_answers_the_next() {
    let worker = worker_with(idle_llm_runner(), FakeEmbeddingRunner::default());

    let panicked = submit_llm(&worker, LlmTask::Summarize).unwrap_err();
    assert!(panicked.contains("panicked"), "{panicked}");
    let answered = submit_llm(&worker, LlmTask::Grammar).unwrap();
    assert_eq!(answered.task, LlmTask::Grammar);
    assert!(worker.status().recent_failures[0]
        .message
        .contains("decoder exploded"));
}

#[test]
fn embedding_lane_survives_a_panicking_query_and_answers_the_next() {
    let (_directory, book) = test_book();
    let worker = worker_with(idle_llm_runner(), FakeEmbeddingRunner::default());

    assert!(submit_book_query(&worker, &book, "panic".into()).is_err());
    assert_eq!(
        submit_book_query(&worker, &book, "fine".into()).unwrap(),
        Embedding(vec![1.0])
    );
}

#[test]
fn dead_generation_lane_fails_running_queued_and_later_jobs_instead_of_blocking() {
    let (started_tx, started_rx) = mpsc::channel();
    let (gate_tx, gate_rx) = mpsc::channel();
    let worker = worker_with(
        FakeLlmRunner {
            started: Some(started_tx),
            gate: Some(gate_rx),
            panic_on_unload: true,
        },
        FakeEmbeddingRunner::default(),
    );

    let running_worker = worker.clone();
    let running = std::thread::spawn(move || submit_llm(&running_worker, LlmTask::Summarize));
    started_rx.recv_timeout(TEST_TIMEOUT).unwrap();
    let queued_worker = worker.clone();
    let queued = std::thread::spawn(move || submit_llm(&queued_worker, LlmTask::Grammar));
    let deadline = Instant::now() + TEST_TIMEOUT;
    while worker.status().pending_llm_jobs == 0 {
        assert!(Instant::now() < deadline, "second job never queued");
        std::thread::yield_now();
    }
    // The running job panics (caught), then unloading panics outside the catch: the thread dies.
    gate_tx.send(()).unwrap();

    assert!(running.join().unwrap().is_err());
    assert!(queued.join().unwrap().is_err());
    let after_death = submit_llm(&worker, LlmTask::Grammar).unwrap_err();
    assert_eq!(after_death, Lane::Generation.stopped_message());

    // The embedding lane is independent and still answers.
    let (_directory, book) = test_book();
    assert!(submit_book_query(&worker, &book, "fine".into()).is_ok());
}

#[test]
fn search_query_is_not_queued_behind_a_running_generation() {
    let (started_tx, started_rx) = mpsc::channel();
    let (gate_tx, gate_rx) = mpsc::channel();
    let worker = worker_with(
        FakeLlmRunner {
            started: Some(started_tx),
            gate: Some(gate_rx),
            panic_on_unload: false,
        },
        FakeEmbeddingRunner::default(),
    );
    let generating_worker = worker.clone();
    let generation = std::thread::spawn(move || submit_llm(&generating_worker, LlmTask::Grammar));
    started_rx.recv_timeout(TEST_TIMEOUT).unwrap();

    let (_directory, book) = test_book();
    assert!(submit_book_query(&worker, &book, "while generating".into()).is_ok());

    gate_tx.send(()).unwrap();
    assert!(generation.join().unwrap().is_ok());
}

fn overdue_note_jobs() -> HashMap<String, NoteJob> {
    let root = PathBuf::from("/tmp/book");
    let job = NoteJob {
        book_root: root.clone(),
        models_root: PathBuf::from("/tmp/models"),
        note_id: "note".into(),
        due_at: Instant::now() - Duration::from_secs(60),
    };
    HashMap::from([(note_job_key(&root, "note"), job)])
}

#[test]
fn blocked_overdue_note_jobs_wait_the_poll_interval_not_zero() {
    let poll = Duration::from_secs(30);
    let blocked_wait = embedding_lane_wait(&overdue_note_jobs(), false, None, poll);
    assert_eq!(blocked_wait, poll);
    let idle_unload_wait = Duration::from_secs(4);
    assert_eq!(
        embedding_lane_wait(&overdue_note_jobs(), false, Some(idle_unload_wait), poll),
        idle_unload_wait
    );
}

#[test]
fn embedding_lane_does_not_spin_while_note_jobs_are_disabled() {
    let loop_wakeups = Arc::new(AtomicUsize::new(0));
    let worker = worker_with(
        idle_llm_runner(),
        FakeEmbeddingRunner {
            loop_wakeups: Arc::clone(&loop_wakeups),
        },
    );
    worker
        .update_policy(LocalAiDevicePolicy {
            generate_note_embeddings: false,
            ..LocalAiDevicePolicy::default()
        })
        .unwrap();
    worker.enqueue_note_path(
        PathBuf::from("/tmp/book"),
        PathBuf::from("/tmp/models"),
        "note".into(),
        true,
    );
    let wakeups_after_enqueue = loop_wakeups.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(300));

    let extra_wakeups = loop_wakeups.load(Ordering::SeqCst) - wakeups_after_enqueue;
    assert!(extra_wakeups <= 2, "lane woke {extra_wakeups} times");
    assert_eq!(worker.status().pending_note_jobs, 1);
}
