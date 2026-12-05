//! Apply/create/update gates: PIN-locked parents, the live lifecycle lock, resolved proposals,
//! and client-sent commentary metadata.

use super::*;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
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
    book.save_note(&note).unwrap();
    note
}

fn pin_lock(book: &Book, note: &Note) {
    let key = set_book_pin(book, "1234", None).unwrap();
    set_note_pin_locked(book, note.id.as_str(), true, &key).unwrap();
}

fn commentary_file_count(book: &Book) -> usize {
    book.read_all_commentary_notes().unwrap().len()
}

fn assert_locked_error(error: CoreError) {
    assert!(matches!(error, CoreError::Locked(_)), "{error:?}");
}

#[test]
fn apply_refuses_a_proposal_on_a_pin_locked_parent_and_leaves_the_ciphertext_alone() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "secret body");
    let proposal = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "replacement",
    )
    .unwrap();
    pin_lock(&book, &parent);
    let locked_before = book.store.read_note(&parent.id).unwrap();

    let error = apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default())
        .expect_err("a PIN-locked parent must not take a plaintext apply");
    assert_locked_error(error);

    let locked_after = book.store.read_note(&parent.id).unwrap();
    assert_eq!(locked_after.body, locked_before.body);
    assert_eq!(locked_after.summary, locked_before.summary);
    assert_eq!(locked_after.encryption, locked_before.encryption);
    let commentary = book
        .read_commentary_note(&NoteId::parse(&proposal.id).unwrap())
        .unwrap();
    assert_ne!(
        commentary.commentary.unwrap().status,
        CommentaryStatus::Merged
    );
}

#[test]
fn apply_gates_on_the_live_unlock_delay_even_for_a_proposal_created_before_the_lock() {
    let (_dir, book) = book();
    let mut parent = parent_note(&book, "original");
    let proposal = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "rushed rewrite",
    )
    .unwrap();
    assert_eq!(
        proposal.commentary.as_ref().unwrap().status,
        CommentaryStatus::Open
    );
    parent.metadata.lifecycle.lock = LockMode::UnlockDelay;
    book.save_note(&parent).unwrap();

    let error = apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default())
        .expect_err("the delay applies to every proposal, whenever it was created");
    assert_locked_error(error);
    assert_eq!(book.store.read_note(&parent.id).unwrap().body, "original");
}

#[test]
fn apply_refuses_dismissed_and_already_merged_proposals() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "original");
    let dismissed = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "dismissed rewrite",
    )
    .unwrap();
    dismiss_commentary(&book, &dismissed.id).unwrap();
    assert!(apply_commentary(&book, &dismissed.id, ApplyCommentaryOptions::default()).is_err());
    assert_eq!(book.store.read_note(&parent.id).unwrap().body, "original");

    let merged = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "accepted rewrite",
    )
    .unwrap();
    apply_commentary(&book, &merged.id, ApplyCommentaryOptions::default()).unwrap();
    let mut later = book.store.read_note(&parent.id).unwrap();
    later.body = "edited after the merge".to_string();
    book.save_note(&later).unwrap();
    assert!(apply_commentary(
        &book,
        &merged.id,
        ApplyCommentaryOptions {
            force_replace: true,
            ..Default::default()
        }
    )
    .is_err());
    assert_eq!(
        book.store.read_note(&parent.id).unwrap().body,
        "edited after the merge"
    );
}

#[test]
fn update_commentary_ignores_client_sent_status_parent_and_merge_base() {
    let (_dir, book) = book();
    let mut parent = parent_note(&book, "original");
    parent.metadata.lifecycle.lock = LockMode::UnlockDelay;
    book.save_note(&parent).unwrap();
    let other_parent = parent_note(&book, "other");
    let proposal = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Proposal,
        "first draft",
    )
    .unwrap();
    let stored_meta = proposal.commentary.clone().unwrap();

    let mut forged = proposal.clone();
    forged.body = "second draft".to_string();
    let forged_meta = forged.commentary.as_mut().unwrap();
    forged_meta.status = CommentaryStatus::Open;
    forged_meta.parent_note_id = other_parent.id.clone();
    forged_meta.base_body_sha256 = Some(sha256_hex("something else"));
    forged_meta.fact_check_passed = Some(true);
    let updated = update_commentary(&book, forged).unwrap();

    assert_eq!(updated.body, "second draft");
    assert_eq!(updated.commentary.as_ref(), Some(&stored_meta));
    let reread = book
        .read_commentary_note(&NoteId::parse(&proposal.id).unwrap())
        .unwrap();
    assert_eq!(reread.commentary.as_ref(), Some(&stored_meta));
    assert_eq!(
        reread.metadata.dates.created,
        proposal.metadata.dates.created
    );
}

#[test]
fn update_commentary_refuses_sealed_commentary_of_a_pin_locked_parent() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "secret body");
    let comment = create_commentary(
        &book,
        parent.id.as_str(),
        CommentaryKind::Comment,
        "my margin note",
    )
    .unwrap();
    pin_lock(&book, &parent);
    let sealed_before = book
        .read_commentary_note(&NoteId::parse(&comment.id).unwrap())
        .unwrap();

    let mut edit = get_commentary(&book, &comment.id).unwrap();
    edit.body = "plaintext edit".to_string();
    assert_locked_error(update_commentary(&book, edit).unwrap_err());

    let sealed_after = book
        .read_commentary_note(&NoteId::parse(&comment.id).unwrap())
        .unwrap();
    assert_eq!(sealed_after.body, sealed_before.body);
    assert_eq!(sealed_after.encryption, sealed_before.encryption);
}

#[test]
fn no_commentary_can_be_created_on_a_pin_locked_parent() {
    let (_dir, book) = book();
    let parent = parent_note(&book, "secret body");
    pin_lock(&book, &parent);
    let locked_parent = book.store.read_note(&parent.id).unwrap();

    for kind in [CommentaryKind::Proposal, CommentaryKind::Comment] {
        let error = create_commentary(&book, parent.id.as_str(), kind, "plaintext").unwrap_err();
        assert_locked_error(error);
    }
    let model_ref = ModelRef {
        provider: "local".to_string(),
        model: "test".to_string(),
    };
    for task in [LlmTask::Rewrite, LlmTask::Summarize, LlmTask::FactCheck] {
        let proposal = Proposal::new(parent.id.clone(), task, model_ref.clone(), "x", false);
        assert_locked_error(create_proposal_commentary(&book, &proposal, None, None).unwrap_err());
    }
    assert_locked_error(
        create_previous_version_commentary(&book, &locked_parent, &locked_parent.body).unwrap_err(),
    );
    assert_eq!(commentary_file_count(&book), 0);
}

#[cfg(feature = "loro")]
mod loro_merge_base {
    use super::*;
    use crate::app::commands::update_note;

    /// The parent has no CRDT sidecar when the proposal is created (it was saved straight to
    /// disk), so the proposal's merge base and the parent's later sidecar must share history.
    #[test]
    fn in_app_edit_after_proposal_creation_merges_with_the_proposal() {
        let (_dir, book) = book();
        assert_eq!(book.config.sync.crdt_backend, crate::crdt::LORO_BACKEND);
        let parent = parent_note(&book, "Alpha.\n\nBeta.");
        let proposal = create_commentary(
            &book,
            parent.id.as_str(),
            CommentaryKind::Proposal,
            "Alpha revised.\n\nBeta.",
        )
        .unwrap();
        let mut edit = NoteDto::from_note(&book.store.read_note(&parent.id).unwrap());
        edit.baseline_body = Some(edit.body.clone());
        edit.body = "Alpha.\n\nBeta.\n\nGamma.".to_string();
        update_note(&book, edit).unwrap();

        let applied =
            apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap();
        assert_eq!(applied.body, "Alpha revised.\n\nBeta.\n\nGamma.");
    }

    /// An edit that bypassed the sidecar (external editor, a direct save) must still survive:
    /// markdown is the source of truth, and the merge base must not have minted ops under the
    /// device peer that a text-rebuilt sidecar would reuse for different text.
    #[test]
    fn edit_outside_the_sidecar_after_proposal_creation_merges_with_the_proposal() {
        let (_dir, book) = book();
        let parent = parent_note(&book, "Alpha.\n\nBeta.");
        let proposal = create_commentary(
            &book,
            parent.id.as_str(),
            CommentaryKind::Proposal,
            "Alpha revised.\n\nBeta.",
        )
        .unwrap();
        let mut external = book.store.read_note(&parent.id).unwrap();
        external.body = "Intro.\n\nAlpha.\n\nBeta.".to_string();
        book.save_note(&external).unwrap();

        let applied =
            apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap();
        assert_eq!(applied.body, "Intro.\n\nAlpha revised.\n\nBeta.");
    }
}
