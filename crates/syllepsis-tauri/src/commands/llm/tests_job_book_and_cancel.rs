//! Queued jobs bind to the book they were queued in, and cancel moves a live job to `Cancelled`
//! and raises its decode flag.

use std::collections::HashMap;

use syllepsis_core::app::llm::{QueuedLlmJobResult, QueuedLlmJobStatus};
use syllepsis_core::llm::prompts::LlmTaskOptions;
use syllepsis_core::llm::LlmTask;
use syllepsis_core::storage::Book;

use syllepsis_core::app::llm::QueuedLlmJobRequest;
use syllepsis_core::config::ModelRef;

use super::queued_jobs::{
    cancel_job_record, record_stored_result, run_queued_llm_job_inner, StoredJobResult,
    CANCELLED_AFTER_STORING_MESSAGE,
};
use super::require_job_book;
use crate::book_lock::lock_book;
use crate::state::AppState;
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

fn rewrite_request(target_note_id: &str) -> QueuedLlmJobRequest {
    QueuedLlmJobRequest {
        target_note_id: target_note_id.into(),
        task: LlmTask::Rewrite,
        model_override: None,
        style_card_id: None,
        style_overrides: None,
        summary_variant: Default::default(),
        rewrite_mode: Default::default(),
        for_proposal_id: None,
    }
}

#[test]
fn a_job_cancelled_while_queued_never_reaches_either_route() {
    let directory = tempfile::tempdir().unwrap();
    let state = AppState::new();
    let mut book = Book::create(directory.path().join("book"), "Book").unwrap();
    let note = syllepsis_core::app::commands::create_note(
        &book,
        syllepsis_core::model::ObjectType::Note,
        "Private plans",
        None,
    )
    .unwrap();
    let book_root = book.root.clone();
    // Routed to a cloud provider: a missed check would build the prompt and try to send it.
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "cloud-model");
    *lock_book(&state.book) = Some(book);

    for route_to_cloud in [true, false] {
        if !route_to_cloud {
            let mut guard = lock_book(&state.book);
            guard.as_mut().unwrap().config.llm.routing.rewrite = ModelRef::local_builtin();
        }
        let options = LlmTaskOptions::default();
        options.cancellation.cancel();

        let error =
            run_queued_llm_job_inner(&state, &rewrite_request(&note.id), &options, &book_root)
                .unwrap_err();

        assert!(error.contains("cancelled"), "{error}");
    }
    assert_eq!(state.local_ai.status().recent_failures.len(), 0);
}

#[test]
fn a_cancel_that_races_the_store_stays_cancelled_and_points_at_the_stored_result() {
    let mut cancelled = record(QueuedLlmJobStatus::Cancelled);
    let proposal = syllepsis_core::llm::Proposal::new(
        syllepsis_core::id::NoteId::generate("note", "Note"),
        LlmTask::Rewrite,
        ModelRef::local_builtin(),
        "text",
        true,
    );

    record_stored_result(
        &mut cancelled,
        Some(proposal.clone()),
        StoredJobResult {
            commentary_id: "commentary".into(),
            auto_applied: false,
            auto_applied_note_id: None,
        },
    );

    assert_eq!(cancelled.result.status, QueuedLlmJobStatus::Cancelled);
    assert_eq!(
        cancelled.result.commentary_id.as_deref(),
        Some("commentary")
    );
    assert_eq!(
        cancelled.result.error.as_deref(),
        Some(CANCELLED_AFTER_STORING_MESSAGE)
    );

    let mut running = record(QueuedLlmJobStatus::Running);
    record_stored_result(
        &mut running,
        Some(proposal),
        StoredJobResult {
            commentary_id: "commentary".into(),
            auto_applied: false,
            auto_applied_note_id: None,
        },
    );
    assert_eq!(running.result.status, QueuedLlmJobStatus::Complete);
    assert!(running.result.error.is_none());
}

#[test]
fn a_proposal_check_job_must_be_a_fact_check_and_never_reaches_a_route_otherwise() {
    let directory = tempfile::tempdir().unwrap();
    let state = AppState::new();
    let mut book = Book::create(directory.path().join("book"), "Book").unwrap();
    let note = syllepsis_core::app::commands::create_note(
        &book,
        syllepsis_core::model::ObjectType::Note,
        "Claims",
        None,
    )
    .unwrap();
    let book_root = book.root.clone();
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "cloud-model");
    *lock_book(&state.book) = Some(book);
    let mut request = rewrite_request(&note.id);
    request.for_proposal_id = Some(note.id.clone());

    let error = run_queued_llm_job_inner(&state, &request, &LlmTaskOptions::default(), &book_root)
        .unwrap_err();

    assert!(error.contains("only a fact-check"), "{error}");
}
