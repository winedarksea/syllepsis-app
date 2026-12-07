//! Merge preview and commit: the draft writes nothing, commit refuses stale drafts, writes the
//! edited text, re-points successors past the sources, and trashes the sources with a pointer.

use super::*;
use crate::app::lifecycle::{set_note_exclude_from_search, set_note_hidden};
use crate::model::{CommentaryKind, PriorKind, PriorRef};

fn note_with_body(book: &Book, title: &str, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    update_note(book, note).unwrap()
}

fn stored(book: &Book, id: &str) -> Note {
    book.store.read_note(&NoteId::parse(id).unwrap()).unwrap()
}

fn set_prior(book: &Book, id: &str, prior: PriorEdge) {
    let mut note = stored(book, id);
    note.prior = Some(prior);
    book.save_note(&note).unwrap();
}

fn follows(id: &str, kind: PriorKind) -> PriorEdge {
    PriorEdge::follows(NoteId::parse(id).unwrap(), kind)
}

fn prior_note(book: &Book, id: &str) -> Option<String> {
    match stored(book, id).prior?.target {
        PriorRef::Note(parent) => Some(parent.as_str().to_string()),
        PriorRef::Category(_) => None,
    }
}

fn draft(book: &Book, target: &NoteDto, sources: &[&NoteDto]) -> MergeDraft {
    prepare_merge(
        book,
        MergeNotesRequest {
            target_note_id: target.id.clone(),
            source_note_ids: sources.iter().map(|note| note.id.clone()).collect(),
        },
    )
    .unwrap()
}

#[test]
fn prepare_merge_writes_nothing_and_keeps_source_titles_in_the_draft_body() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "Target", "target text");
    let source = note_with_body(&book, "Source title", "source text");
    let target_before = stored(&book, &target.id);

    let merge_draft = draft(&book, &target, &[&source]);

    assert_eq!(
        merge_draft.body,
        "target text\n\n---\n\n**Source title**\n\nsource text"
    );
    assert_eq!(merge_draft.base_content_hashes.len(), 2);
    assert!(merge_draft.base_content_hashes.contains_key(&source.id));
    assert_eq!(stored(&book, &target.id), target_before);
    let source_after = stored(&book, &source.id);
    assert!(source_after
        .metadata
        .lifecycle
        .marked_for_deletion_at
        .is_none());
    assert!(source_after.metadata.lifecycle.merged_into.is_none());
}

#[test]
fn commit_writes_the_edited_text_and_trashes_sources_with_merged_into() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "Target", "target text");
    let source = note_with_body(&book, "Source", "source text");
    crate::app::commentary::create_commentary(
        &book,
        &source.id,
        CommentaryKind::Proposal,
        "proposal",
    )
    .unwrap();
    let mut edited: MergeCommitRequest = draft(&book, &target, &[&source]).into();
    edited.body = "hand-unified text".into();
    edited.title = "Unified".into();

    let result = commit_merge(&book, edited).unwrap();

    assert!(result.follow_through_warnings.is_empty());
    assert_eq!(result.trashed_source_note_ids, vec![source.id.clone()]);
    let target_after = stored(&book, &target.id);
    assert_eq!(target_after.body, "hand-unified text");
    assert_eq!(target_after.title, "Unified");
    let source_after = stored(&book, &source.id);
    assert_eq!(
        source_after.body, "source text",
        "the source keeps its text"
    );
    assert!(source_after
        .metadata
        .lifecycle
        .marked_for_deletion_at
        .is_some());
    assert_eq!(
        source_after
            .metadata
            .lifecycle
            .merged_into
            .as_ref()
            .map(|id| id.as_str()),
        Some(target.id.as_str())
    );
    let commentary = book.read_all_commentary_notes().unwrap();
    assert!(commentary
        .iter()
        .all(|note| note.metadata.lifecycle.marked_for_deletion_at.is_some()));
}

#[test]
fn commit_refuses_with_a_conflict_when_the_target_or_a_source_changed_after_prepare() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "Target", "target text");
    let source = note_with_body(&book, "Source", "source text");

    let stale_source_draft = draft(&book, &target, &[&source]);
    let mut source_edit = NoteDto::from_note(&stored(&book, &source.id));
    source_edit.body = "source text, edited elsewhere".into();
    update_note(&book, source_edit).unwrap();
    let error = commit_merge(&book, stale_source_draft.into()).unwrap_err();
    assert!(matches!(error, CoreError::Conflict(_)), "{error}");

    let stale_target_draft = draft(&book, &target, &[&source]);
    let mut target_edit = NoteDto::from_note(&stored(&book, &target.id));
    target_edit.body = "target text, edited elsewhere".into();
    update_note(&book, target_edit).unwrap();
    let error = commit_merge(&book, stale_target_draft.into()).unwrap_err();
    assert!(matches!(error, CoreError::Conflict(_)), "{error}");

    // Nothing moved: both notes keep their newest text and the source is not trashed.
    assert_eq!(
        stored(&book, &target.id).body,
        "target text, edited elsewhere"
    );
    let source_after = stored(&book, &source.id);
    assert_eq!(source_after.body, "source text, edited elsewhere");
    assert!(source_after
        .metadata
        .lifecycle
        .marked_for_deletion_at
        .is_none());
}

#[test]
fn commit_refuses_a_source_the_draft_never_showed() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "Target", "T");
    let shown = note_with_body(&book, "Shown", "S");
    let unshown = note_with_body(&book, "Unshown", "U");
    let mut edited: MergeCommitRequest = draft(&book, &target, &[&shown]).into();
    edited.source_note_ids.push(unshown.id.clone());

    assert!(commit_merge(&book, edited).is_err());
    assert!(stored(&book, &unshown.id)
        .metadata
        .lifecycle
        .marked_for_deletion_at
        .is_none());
}

#[test]
fn commit_recomputes_privacy_so_a_hidden_source_still_hides_the_target() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "Target", "T");
    let source = note_with_body(&book, "Source", "S");
    let merge_draft = draft(&book, &target, &[&source]);
    assert!(!merge_draft.privacy.flags.hidden);
    // Privacy changes are not part of the content hash: commit picks up the newer flags.
    set_note_hidden(&book, &source.id, true).unwrap();
    set_note_exclude_from_search(&book, &source.id, true).unwrap();

    let result = commit_merge(&book, merge_draft.into()).unwrap();

    assert!(result.privacy.flags.hidden);
    let lifecycle = stored(&book, &target.id).metadata.lifecycle;
    assert!(lifecycle.hidden && lifecycle.exclude_from_search);
}

#[test]
fn commit_repoints_successors_to_the_nearest_kept_predecessor() {
    let (_dir, book) = book();
    // Order: target → first source → second source → follower; and the target-led chain must
    // continue after the target once both sources are trashed.
    let target = note_with_body(&book, "Target", "T");
    let first_source = note_with_body(&book, "First", "1");
    let second_source = note_with_body(&book, "Second", "2");
    let follower = note_with_body(&book, "Follower", "F");
    set_prior(
        &book,
        &first_source.id,
        follows(&target.id, PriorKind::NewParagraph),
    );
    set_prior(
        &book,
        &second_source.id,
        follows(&first_source.id, PriorKind::NewParagraph),
    );
    set_prior(
        &book,
        &follower.id,
        follows(&second_source.id, PriorKind::BulletPoint),
    );

    let merge_draft = draft(&book, &target, &[&first_source, &second_source]);
    assert_eq!(merge_draft.successor_repoints.len(), 1);
    assert_eq!(merge_draft.successor_repoints[0].note_id, follower.id);
    let result = commit_merge(&book, merge_draft.into()).unwrap();

    assert_eq!(result.repositioned_note_ids, vec![follower.id.clone()]);
    assert_eq!(
        prior_note(&book, &follower.id).as_deref(),
        Some(target.id.as_str())
    );
    assert_eq!(
        stored(&book, &follower.id).prior.unwrap().kind,
        PriorKind::BulletPoint
    );
}

#[test]
fn commit_moves_a_target_that_followed_a_source_to_the_sources_predecessor() {
    let (_dir, book) = book();
    let head = note_with_body(&book, "Head", "H");
    let source = note_with_body(&book, "Source", "S");
    let target = note_with_body(&book, "Target", "T");
    set_prior(
        &book,
        &source.id,
        follows(&head.id, PriorKind::NewParagraph),
    );
    set_prior(
        &book,
        &target.id,
        follows(&source.id, PriorKind::NewParagraph),
    );

    let result = commit_merge(&book, draft(&book, &target, &[&source]).into()).unwrap();

    assert_eq!(result.repositioned_note_ids, vec![target.id.clone()]);
    assert_eq!(
        prior_note(&book, &target.id).as_deref(),
        Some(head.id.as_str())
    );
    assert!(stored(&book, &target.id).body.contains('S'));
}

#[test]
fn an_editor_save_cannot_drop_or_forge_merged_into() {
    let (_dir, book) = book();
    let target = note_with_body(&book, "Target", "T");
    let source = note_with_body(&book, "Source", "S");
    commit_merge(&book, draft(&book, &target, &[&source]).into()).unwrap();

    let mut stale_dto = NoteDto::from_note(&stored(&book, &source.id));
    stale_dto.metadata.lifecycle.merged_into = None;
    update_note(&book, stale_dto).unwrap();
    assert!(stored(&book, &source.id)
        .metadata
        .lifecycle
        .merged_into
        .is_some());

    let mut forged = NoteDto::from_note(&stored(&book, &target.id));
    forged.metadata.lifecycle.merged_into = Some(NoteId::parse(&source.id).unwrap());
    update_note(&book, forged).unwrap();
    assert!(stored(&book, &target.id)
        .metadata
        .lifecycle
        .merged_into
        .is_none());
}
