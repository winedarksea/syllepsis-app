//! An unreadable CRDT sidecar is never reseeded under the device peer: the note text is still
//! saved, the sidecar bytes stay exactly as they were, and no merge pretends to share its history.

use super::save_path::{
    editor_save_of_locked_note, pin_locked_note_with_body, stored_plaintext_body,
};
use super::*;

const GARBAGE_SIDECAR_BYTES: &[u8] = b"\x00\x01 truncated by a sync copy";

fn save_with_baseline(book: &Book, dto: &NoteDto, body: &str) -> NoteDto {
    let mut edit = dto.clone();
    edit.baseline_body = Some(dto.body.clone());
    edit.body = body.to_string();
    update_note(book, edit).unwrap()
}

fn corrupt_sidecar(book: &Book, id: &str) -> std::path::PathBuf {
    let path = layout::crdt_sidecar_path(&book.root, &NoteId::parse(id).unwrap());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, GARBAGE_SIDECAR_BYTES).unwrap();
    path
}

#[test]
fn save_over_an_unreadable_sidecar_saves_the_text_and_leaves_the_sidecar_bytes_alone() {
    let (_dir, book) = book();
    let created = create_note(&book, ObjectType::Note, "Essay", None).unwrap();
    let v1 = save_with_baseline(&book, &created, "Alpha.");
    let sidecar_path = corrupt_sidecar(&book, &v1.id);

    save_with_baseline(&book, &v1, "Alpha.\nBeta.");

    let stored = book
        .store
        .read_note(&NoteId::parse(&v1.id).unwrap())
        .unwrap();
    assert_eq!(stored.body, "Alpha.\nBeta.");
    assert_eq!(std::fs::read(&sidecar_path).unwrap(), GARBAGE_SIDECAR_BYTES);
}

#[test]
fn pin_locked_save_over_an_unreadable_sidecar_leaves_the_sidecar_bytes_alone() {
    let (_dir, book) = book();
    let (id, key) = pin_locked_note_with_body(&book, "secret v1");
    let sidecar_path = corrupt_sidecar(&book, &id);

    let dto = editor_save_of_locked_note(&book, &id, "secret v2", "secret v1", &key);
    update_note(&book, dto).unwrap();

    assert_eq!(stored_plaintext_body(&book, &id, &key), "secret v2");
    assert_eq!(std::fs::read(&sidecar_path).unwrap(), GARBAGE_SIDECAR_BYTES);
}

#[cfg(feature = "loro")]
#[test]
fn proposal_against_an_unreadable_sidecar_keeps_its_bytes_and_refuses_a_blind_merge() {
    use crate::app::commentary::{apply_commentary, create_commentary, ApplyCommentaryOptions};
    use crate::model::CommentaryKind;
    let (_dir, book) = book();
    let created = create_note(&book, ObjectType::Note, "Essay", None).unwrap();
    let v1 = save_with_baseline(&book, &created, "Alpha.\n\nBeta.");
    let sidecar_path = corrupt_sidecar(&book, &v1.id);

    let proposal = create_commentary(
        &book,
        &v1.id,
        CommentaryKind::Proposal,
        "Alpha revised.\n\nBeta.",
    )
    .unwrap();
    assert_eq!(std::fs::read(&sidecar_path).unwrap(), GARBAGE_SIDECAR_BYTES);
    save_with_baseline(&book, &v1, "Alpha.\n\nBeta.\n\nGamma.");

    let applied = apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default());

    assert!(applied.is_err(), "{applied:?}");
    let stored = book
        .store
        .read_note(&NoteId::parse(&v1.id).unwrap())
        .unwrap();
    assert_eq!(stored.body, "Alpha.\n\nBeta.\n\nGamma.");
    assert_eq!(std::fs::read(&sidecar_path).unwrap(), GARBAGE_SIDECAR_BYTES);
}
