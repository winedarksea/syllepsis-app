//! Locking a note must leave no plaintext copy of it in its commentary children, and unlocking
//! (or rotating, or removing the PIN) must give that commentary back intact.

use super::*;
use crate::app::commentary::{create_commentary, create_previous_version_commentary};
use crate::crdt::{CrdtBackend, LwwBackend};
use crate::model::{CommentaryKind, ObjectType};
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

const SECRET_BODY: &str = "the secret diary entry";
const PROPOSAL_BODY: &str = "a user-written rewrite proposal";
const PREVIOUS_VERSION_BODY: &str = "an older secret draft";

pub(super) struct BookWithCommentedNote {
    pub(super) _dir: tempfile::TempDir,
    pub(super) book: Book,
    pub(super) key: BookKey,
    pub(super) note_id: NoteId,
}

/// A PIN-configured book with one note that has a proposal (with merge base) and a previous
/// version footnote, plus a plaintext CRDT sidecar on the proposal.
pub(super) fn book_with_commented_note() -> BookWithCommentedNote {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = SECRET_BODY.into();
    book.save_note(&note).unwrap();
    let proposal = create_commentary(
        &book,
        note.id.as_str(),
        CommentaryKind::Proposal,
        PROPOSAL_BODY,
    )
    .unwrap();
    create_previous_version_commentary(&book, &note, PREVIOUS_VERSION_BODY).unwrap();

    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let proposal_id = NoteId::parse(&proposal.id).unwrap();
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &proposal_id),
        &LwwBackend
            .new_document(&actor, PROPOSAL_BODY)
            .snapshot()
            .unwrap(),
    )
    .unwrap();
    BookWithCommentedNote {
        _dir: dir,
        book,
        key,
        note_id: note.id,
    }
}

/// Every file under `_commentary/` and `_crdt/`, concatenated as lossy text.
fn commentary_and_sidecar_text(book: &Book) -> String {
    let mut text = String::new();
    for dir in [
        layout::commentary_dir(&book.root),
        layout::crdt_dir(&book.root),
    ] {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            text.push_str(&String::from_utf8_lossy(&bytes));
        }
    }
    text
}

pub(super) fn assert_no_plaintext_copies(book: &Book) {
    let on_disk = commentary_and_sidecar_text(book);
    for plaintext in [SECRET_BODY, PROPOSAL_BODY, PREVIOUS_VERSION_BODY] {
        assert!(
            !on_disk.contains(plaintext),
            "plaintext {plaintext:?} survived the lock on disk"
        );
    }
}

pub(super) fn assert_commentary_restored(book: &Book, note_id: &NoteId) {
    let children = crate::app::commentary::list_commentary(book, note_id.as_str(), true).unwrap();
    assert_eq!(children.len(), 2);
    let bodies = children.iter().map(|c| c.body.as_str()).collect::<Vec<_>>();
    assert!(bodies.contains(&PROPOSAL_BODY), "{bodies:?}");
    assert!(bodies.contains(&PREVIOUS_VERSION_BODY), "{bodies:?}");
    let proposal = children.iter().find(|c| c.body == PROPOSAL_BODY).unwrap();
    assert_eq!(proposal.metadata.base_body.as_deref(), Some(SECRET_BODY));
    assert!(proposal.metadata.base_crdt_snapshot_b64.is_some());
    for child in book.read_all_commentary_notes().unwrap() {
        assert!(!child.is_pin_locked());
    }
}

#[test]
fn locking_seals_every_commentary_copy_and_unlocking_restores_it() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;

    let locked = set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();
    assert_eq!(locked.commentary_objects_transitioned, 2);
    assert_no_plaintext_copies(book);
    for child in book.read_all_commentary_notes().unwrap() {
        assert!(child.is_pin_locked());
        assert!(!child.is_searchable());
    }

    let unlocked =
        set_note_pin_locked(book, fixture.note_id.as_str(), false, &fixture.key).unwrap();
    assert_eq!(unlocked.commentary_objects_transitioned, 2);
    assert!(!unlocked.recovered_from_stale_base);
    assert_eq!(unlocked.note.body, SECRET_BODY);
    assert_commentary_restored(book, &fixture.note_id);
}

#[test]
fn rotation_reseals_commentary_under_the_new_key() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;
    set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();

    let new_key = change_book_pin(book, "1234", "5678", None).unwrap().new_key;
    for child in book.read_all_commentary_notes().unwrap() {
        assert_eq!(child.encryption.as_ref().unwrap().key_id, new_key.key_id());
    }
    assert_no_plaintext_copies(book);

    set_note_pin_locked(book, fixture.note_id.as_str(), false, &new_key).unwrap();
    assert_commentary_restored(book, &fixture.note_id);
}

#[test]
fn rotation_reseeds_locked_sidecars_with_new_key_ciphertext() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;
    set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &fixture.note_id);
    let old_sidecar = std::fs::read(&sidecar_path).unwrap();

    change_book_pin(book, "1234", "5678", None).unwrap();

    let stored = book.store.read_note(&fixture.note_id).unwrap();
    let new_sidecar = std::fs::read(&sidecar_path).unwrap();
    assert_ne!(new_sidecar, old_sidecar);
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let doc = LwwBackend.load_document(&actor, &new_sidecar).unwrap();
    assert_eq!(doc.text(), stored.body);
}

#[test]
fn removing_the_pin_unseals_commentary_including_orphans() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;
    set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();
    // An orphan: a locked note with commentary, whose note file is then removed.
    let mut doomed = book.new_note(ObjectType::Note, "doomed").unwrap();
    doomed.body = "doomed body".into();
    book.save_note(&doomed).unwrap();
    let orphan =
        create_commentary(book, doomed.id.as_str(), CommentaryKind::Comment, "orphan").unwrap();
    set_note_pin_locked(book, doomed.id.as_str(), true, &fixture.key).unwrap();
    book.store.delete_note(&doomed.id).unwrap();

    remove_book_pin(book, &fixture.key).unwrap();
    assert!(!is_pin_configured(book));
    let orphan_after = book
        .read_commentary_note(&NoteId::parse(&orphan.id).unwrap())
        .unwrap();
    assert!(!orphan_after.is_pin_locked());
    assert_eq!(orphan_after.body, "orphan");
    let children =
        crate::app::commentary::list_commentary(book, fixture.note_id.as_str(), true).unwrap();
    assert_eq!(children.len(), 2);
    assert!(children.iter().any(|c| c.body == PROPOSAL_BODY));
    assert_eq!(
        book.store.read_note(&fixture.note_id).unwrap().body,
        SECRET_BODY
    );
}

#[test]
fn unlock_reports_a_body_recovered_from_a_stale_commentary_base() {
    let fixture = book_with_commented_note();
    let book = &fixture.book;
    set_note_pin_locked(book, fixture.note_id.as_str(), true, &fixture.key).unwrap();
    // Corrupt the body ciphertext and make the sidecar unusable, so only the sealed merge base
    // can supply the body.
    let mut stored = book.store.read_note(&fixture.note_id).unwrap();
    stored.body.push('A');
    book.save_note(&stored).unwrap();
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &fixture.note_id),
        &LwwBackend
            .new_document(&actor, &stored.body)
            .snapshot()
            .unwrap(),
    )
    .unwrap();

    let unlocked =
        set_note_pin_locked(book, fixture.note_id.as_str(), false, &fixture.key).unwrap();
    assert!(unlocked.recovered_from_stale_base);
    assert_eq!(unlocked.note.body, SECRET_BODY);
}
