//! Note job scheduling: the privacy gate, the short first-embed debounce, and the completion
//! listener that announces a written sidecar.

use std::sync::mpsc::Sender;

use syllepsis_core::llm::Proposal;
use syllepsis_core::model::{Category, ObjectType};

use super::runners::{EmbeddingLaneRunner, LlmLaneRunner, NoteEmbedOutcome};
use super::*;

const TEST_TIMEOUT: Duration = Duration::from_secs(10);

fn book_with_models_root(directory: &Path) -> Book {
    Book::create(directory.join("book"), "Enqueue")
        .unwrap()
        .with_models_root(directory.join("models"))
}

/// A worker whose note jobs never run, so queued jobs stay inspectable.
fn worker_that_never_runs_note_jobs() -> LocalAiWorker {
    let worker = LocalAiWorker::new();
    worker
        .update_policy(LocalAiDevicePolicy {
            generate_note_embeddings: false,
            ..LocalAiDevicePolicy::default()
        })
        .unwrap();
    worker
}

#[test]
fn a_note_without_any_embedding_uses_the_first_embedding_debounce() {
    let directory = tempfile::tempdir().unwrap();
    let book = book_with_models_root(directory.path());
    let worker = worker_that_never_runs_note_jobs();
    let policy = worker.policy();
    let mut new_capture = book.new_note(ObjectType::Note, "New capture").unwrap();
    new_capture.body = "first words".into();
    book.store.write_note(&new_capture).unwrap();
    let mut embedded_before = book.new_note(ObjectType::Note, "Embedded before").unwrap();
    embedded_before.body = "older words".into();
    book.store.write_note(&embedded_before).unwrap();
    let sidecar_path = layout::embedding_sidecar_path(&book.root, &embedded_before.id);
    std::fs::create_dir_all(sidecar_path.parent().unwrap()).unwrap();
    std::fs::write(&sidecar_path, b"stale sidecar").unwrap();

    worker
        .enqueue_note(&book, new_capture.id.to_string(), false)
        .unwrap();
    worker
        .enqueue_note(&book, embedded_before.id.to_string(), false)
        .unwrap();

    assert_eq!(
        worker.pending_note_job_delay_seconds(new_capture.id.as_str()),
        Some(policy.first_embedding_debounce_seconds)
    );
    assert_eq!(
        worker.pending_note_job_delay_seconds(embedded_before.id.as_str()),
        Some(policy.note_embedding_debounce_seconds)
    );
}

#[test]
fn enqueue_note_refuses_notes_hidden_or_excluded_by_a_category() {
    let directory = tempfile::tempdir().unwrap();
    let book = book_with_models_root(directory.path());
    let worker = worker_that_never_runs_note_jobs();
    let mut hiding = Category::new("diary");
    hiding.hide_tagged_notes = true;
    book.store.write_category(&hiding).unwrap();
    let mut excluding = Category::new("drafts");
    excluding.exclude_from_search = true;
    book.store.write_category(&excluding).unwrap();
    for category in ["diary", "drafts"] {
        let mut note = book.new_note(ObjectType::Note, category).unwrap();
        note.categories = vec![category.into()];
        book.store.write_note(&note).unwrap();
        worker
            .enqueue_note(&book, note.id.to_string(), true)
            .unwrap();
    }
    assert!(worker.pending_note_job_ids().is_empty());
}

struct UnusedLlmRunner;

impl LlmLaneRunner for UnusedLlmRunner {
    fn run_llm(&mut self, _job: &LlmJob) -> Result<Proposal, String> {
        Err("not used".into())
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

/// Answers each note job with the outcome named by its note id.
struct OutcomeByNoteIdRunner;

impl EmbeddingLaneRunner for OutcomeByNoteIdRunner {
    fn embed_query(&mut self, _job: &QueryJob) -> Result<Embedding, String> {
        Ok(Embedding(vec![1.0]))
    }
    fn embed_note(&mut self, job: &NoteJob) -> Result<NoteEmbedOutcome, String> {
        Ok(match job.note_id.as_str() {
            "embedded" => NoteEmbedOutcome::Embedded,
            "gated" => NoteEmbedOutcome::NotPermitted,
            _ => NoteEmbedOutcome::NoteNoLongerExists,
        })
    }
    fn has_loaded_model(&self) -> bool {
        false
    }
    fn unload_model(&mut self) {}
}

#[test]
fn only_a_written_sidecar_is_announced_to_the_listener() {
    let worker = LocalAiWorker::with_runners(
        || UnusedLlmRunner,
        || OutcomeByNoteIdRunner,
        LocalAiWorkerTimings::default(),
    );
    let (announced_sender, announced_receiver) = std::sync::mpsc::channel();
    let announced_sender: Mutex<Sender<NoteEmbeddedEvent>> = Mutex::new(announced_sender);
    worker.set_note_embedded_listener(move |event| {
        let _ = announced_sender.lock().unwrap().send(event.clone());
    });
    let root = PathBuf::from("/tmp/listener-book");
    for note_id in ["gated", "deleted", "embedded"] {
        worker.enqueue_note_path(
            root.clone(),
            PathBuf::from("/tmp/models"),
            note_id.into(),
            true,
        );
    }

    let announced = announced_receiver.recv_timeout(TEST_TIMEOUT).unwrap();
    assert_eq!(
        announced,
        NoteEmbeddedEvent {
            book_root: root,
            note_id: "embedded".into()
        }
    );
    assert!(announced_receiver
        .recv_timeout(Duration::from_millis(300))
        .is_err());
}

#[test]
fn the_stale_sweep_stops_between_notes_once_asked() {
    let directory = tempfile::tempdir().unwrap();
    let book = book_with_models_root(directory.path());
    let worker = worker_that_never_runs_note_jobs();
    for title in ["One", "Two"] {
        let mut note = book.new_note(ObjectType::Note, title).unwrap();
        note.body = format!("{title} body");
        book.store.write_note(&note).unwrap();
    }
    let stopped = std::sync::atomic::AtomicBool::new(true);
    assert_eq!(
        worker
            .enqueue_all_stale_until_stopped(&book, false, &stopped)
            .unwrap(),
        0
    );
    assert_eq!(worker.enqueue_all_stale(&book, false).unwrap(), 2);
    assert_eq!(worker.pending_note_job_ids().len(), 2);
}
