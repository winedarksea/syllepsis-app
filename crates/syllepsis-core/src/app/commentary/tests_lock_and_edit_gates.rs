//! The live lock gates every proposal target from when the lock was set; editing a proposal drops
//! the fact-check that approved its old text; a commentary edit refuses when the parent's lock
//! state cannot be read.

use chrono::Duration;

use super::*;
use crate::config::ModelRef;
use crate::model::ObjectType;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn parent_note(book: &Book, body: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, "Parent").unwrap();
    note.body = body.to_string();
    note.summary = "hand-written summary".to_string();
    book.save_note(&note).unwrap();
    note
}

fn backdate_commentary(book: &Book, commentary_id: &str, days: i64) {
    let mut commentary = book
        .read_commentary_note(&NoteId::parse(commentary_id).unwrap())
        .unwrap();
    let long_ago = Utc::now() - Duration::days(days);
    commentary.metadata.dates.created = long_ago;
    commentary.metadata.dates.updated = long_ago;
    book.save_commentary_note(&commentary).unwrap();
}

fn ai_proposal(book: &Book, parent: &Note, task: LlmTask, content: &str) -> NoteDto {
    let mut proposal = Proposal::new(
        parent.id.clone(),
        task,
        ModelRef::new("local", "test"),
        content,
        true,
    );
    proposal.base_body_sha256 = Some(sha256_hex(&parent.body));
    proposal.base_summary_sha256 = Some(sha256_hex(&parent.summary));
    create_proposal_commentary(book, &proposal, None, None).unwrap()
}

fn assert_locked_error(error: CoreError) {
    assert!(matches!(error, CoreError::Locked(_)), "{error:?}");
}

#[test]
fn a_proposal_written_long_before_the_lock_still_waits_the_unlock_delay() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "original");
    let proposal = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "old rewrite",
    )
    .unwrap();
    backdate_commentary(&book, &proposal.id, 30);
    crate::app::lifecycle::set_note_lock(&book, parent.id.as_str(), LockMode::UnlockDelay).unwrap();

    assert_locked_error(
        apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap_err(),
    );
    assert_eq!(book.store.read_note(&parent.id).unwrap().body, "original");
}

#[test]
fn summary_and_category_proposals_wait_the_unlock_delay_too() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "original");
    crate::app::lifecycle::set_note_lock(&book, parent.id.as_str(), LockMode::UnlockDelay).unwrap();
    let parent = book.store.read_note(&parent.id).unwrap();
    let summary = ai_proposal(&book, &parent, LlmTask::Summarize, "rushed summary");
    let categories = ai_proposal(&book, &parent, LlmTask::CategorySuggest, "rushed, tags");

    for proposal in [&summary, &categories] {
        assert_locked_error(
            apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap_err(),
        );
    }
    let after = book.store.read_note(&parent.id).unwrap();
    assert_eq!(after.summary, "hand-written summary");
    assert_eq!(after.categories, parent.categories);
}

#[test]
fn editing_a_proposal_drops_the_fact_check_that_approved_its_old_text() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "original");
    crate::app::lifecycle::set_note_lock(&book, parent.id.as_str(), LockMode::FactCheckGate)
        .unwrap();
    let proposal = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "checked text",
    )
    .unwrap();
    let mut fact_check_meta = CommentaryMetadata::new(
        parent.id.clone(),
        CommentaryKind::FactCheck,
        CommentarySource::Ai,
    );
    fact_check_meta.fact_check_passed = Some(true);
    fact_check_meta.approves_commentary_id = Some(NoteId::parse(&proposal.id).unwrap());
    fact_check_meta.fact_checked_text_sha256 =
        Some(crate::app::llm::note_body_sha256_hex("checked text"));
    let fact_check = book
        .new_commentary_note("fact check", fact_check_meta)
        .unwrap();
    book.save_commentary_note(&fact_check).unwrap();

    // A title-only edit keeps the check.
    let mut retitled = get_commentary(&book, &proposal.id).unwrap();
    retitled.title = "Renamed proposal".to_string();
    update_commentary(&book, retitled).unwrap();
    assert!(fact_check_passes_for(
        &book,
        &NoteId::parse(&proposal.id).unwrap(),
        "checked text",
        None
    )
    .unwrap());

    let mut edited = get_commentary(&book, &proposal.id).unwrap();
    edited.body = "unchecked claims added".to_string();
    update_commentary(&book, edited).unwrap();

    assert_locked_error(
        apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap_err(),
    );
    assert_eq!(book.store.read_note(&parent.id).unwrap().body, "original");
    // The fact-check stays as feedback; it just no longer approves the edited text.
    let kept = book.read_commentary_note(&fact_check.id).unwrap();
    assert_eq!(kept.commentary.unwrap().approves_commentary_id, None);
}

#[test]
fn commentary_edit_refuses_when_the_parent_file_cannot_be_indexed() {
    let (dir, book) = book();
    let parent = parent_note(&book, "original");
    let comment = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Comment,
        "margin note",
    )
    .unwrap();
    // A git conflict marker in the parent's frontmatter: its id (and lock state) is unreadable.
    let parent_path = dir
        .path()
        .join(crate::storage::layout::note_filename(&parent.id));
    std::fs::write(&parent_path, "---\n<<<<<<< HEAD\nid: [broken\n---\nbody\n").unwrap();
    let reopened = Book::open(dir.path()).unwrap();

    let mut edit = get_commentary(&reopened, &comment.id).unwrap();
    edit.body = "edited without knowing the parent's lock".to_string();
    assert!(update_commentary(&reopened, edit).is_err());
    let stored = reopened
        .read_commentary_note(&NoteId::parse(&comment.id).unwrap())
        .unwrap();
    assert_eq!(stored.body, "margin note");
}
