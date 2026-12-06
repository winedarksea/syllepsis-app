//! Queued jobs bind to the book they were queued in, and cancel moves a live job to `Cancelled`
//! and raises its decode flag.

use std::collections::HashMap;

use syllepsis_core::app::llm::{QueuedLlmJobResult, QueuedLlmJobStatus};
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::LlmTask;
use syllepsis_core::storage::Book;

use super::queued_jobs::cancel_job_record;
use super::require_job_book;
use crate::state::QueuedLlmJobRecord;

fn record(status: QueuedLlmJobStatus) -> QueuedLlmJobRecord {
    QueuedLlmJobRecord {
        result: QueuedLlmJobResult {
            job_id: "job".into(),
            status,
            target_note_id: "note".into(),
            task: LlmTask::Rewrite,
            proposal: None,
            commentary_id: None,
            auto_applied: false,
            error: None,
        },
        options: LlmTaskOptions::default(),
        dismissed: false,
        book_root: "/books/a".into(),
    }
}

#[test]
fn a_job_result_is_refused_when_another_book_is_open() {
    let directory = tempfile::tempdir().unwrap();
    let queued_in = Book::create(directory.path().join("original"), "Original").unwrap();
    let copy = Book::create(directory.path().join("copy"), "Copy").unwrap();

    assert!(require_job_book(Some(&queued_in), &queued_in.root).is_ok());
    let other_book = require_job_book(Some(&copy), &queued_in.root)
        .err()
        .expect("another open book is refused");
    assert!(other_book.contains("the book changed"), "{other_book}");
    let closed = require_job_book(None, &queued_in.root)
        .err()
        .expect("no open book is refused");
    assert!(closed.contains("the book changed"), "{closed}");
}

#[test]
fn cancelling_a_queued_or_running_job_marks_it_cancelled_and_raises_its_flag() {
    for status in [QueuedLlmJobStatus::Queued, QueuedLlmJobStatus::Running] {
        let mut jobs = HashMap::from([("job".to_string(), record(status))]);

        let result = cancel_job_record(&mut jobs, "job").unwrap();

        assert_eq!(result.status, QueuedLlmJobStatus::Cancelled);
        assert!(jobs["job"].options.cancellation.is_cancelled());
    }
}

#[test]
fn a_finished_job_cannot_be_cancelled() {
    for status in [QueuedLlmJobStatus::Complete, QueuedLlmJobStatus::Failed] {
        let mut jobs = HashMap::from([("job".to_string(), record(status.clone()))]);

        assert!(cancel_job_record(&mut jobs, "job").is_err());
        assert_eq!(jobs["job"].result.status, status);
        assert!(!jobs["job"].options.cancellation.is_cancelled());
    }
    assert!(cancel_job_record(&mut HashMap::new(), "missing").is_err());
}
