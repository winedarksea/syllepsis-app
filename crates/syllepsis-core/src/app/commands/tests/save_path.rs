//! Save-path safety: PIN-locked notes never go through a CRDT merge or a ciphertext proposal,
//! an unreadable stored note refuses the save instead of being recreated, and derived CRDT
//! replicas (proposal apply, stale-save reconcile) never reuse the device's Loro peer id.

use super::*;
use crate::app::commentary::list_commentary;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::pinlock::{decrypt_note, encrypt_for_save, BookKey};

/// A saved note with `body`, then PIN-locked. Returns the note id and the book key.
pub(super) fn pin_locked_note_with_body(book: &Book, body: &str) -> (String, BookKey) {
    let key = set_book_pin(book, "1234", None).unwrap();
    let mut dto = create_note(book, ObjectType::Note, "Diary", None).unwrap();
    dto.body = body.to_string();
    let saved = update_note(book, dto).unwrap();
    set_note_pin_locked(book, &saved.id, true, &key).unwrap();
    (saved.id, key)
}

/// What the tauri boundary sends for an unlocked PIN-locked note: the stored DTO re-encrypted
/// for `new_body`, with the editor's plaintext `baseline_body`.
pub(super) fn editor_save_of_locked_note(
    book: &Book,
    id: &str,
    new_body: &str,
    baseline_plaintext: &str,
    key: &BookKey,
) -> NoteDto {
    let mut stored = book.store.read_note(&NoteId::parse(id).unwrap()).unwrap();
    let plaintext = decrypt_note(&stored, key).unwrap();
    encrypt_for_save(&mut stored, &plaintext.summary, new_body, key).unwrap();
    // `from_note` blanks a locked note's content; the tauri boundary copies the ciphertext back.
    let mut dto = NoteDto::from_note(&stored);
    dto.summary = stored.summary.clone();
    dto.body = stored.body.clone();
    dto.encryption = stored.encryption.clone();
    dto.baseline_body = Some(baseline_plaintext.to_string());
    dto
}

pub(super) fn stored_plaintext_body(book: &Book, id: &str, key: &BookKey) -> String {
    let stored = book.store.read_note(&NoteId::parse(id).unwrap()).unwrap();
    decrypt_note(&stored, key).unwrap().body
}

#[test]
fn saving_an_unlocked_pin_locked_note_with_a_baseline_skips_the_crdt_merge() {
    let (_dir, book) = book();
    let (id, key) = pin_locked_note_with_body(&book, "secret v1");

    let dto = editor_save_of_locked_note(&book, &id, "secret v2", "secret v1", &key);
    update_note(&book, dto).unwrap();

    assert_eq!(stored_plaintext_body(&book, &id, &key), "secret v2");
    assert!(
        list_commentary(&book, &id, true).unwrap().is_empty(),
        "a PIN-locked save must not write a proposal holding ciphertext"
    );
}

#[test]
fn body_change_to_a_pin_locked_note_with_a_lifecycle_lock_is_refused_and_stays_decryptable() {
    let (_dir, book) = book();
    let mut dto = create_note(&book, ObjectType::Note, "Diary", None).unwrap();
    dto.body = "secret v1".to_string();
    let saved = update_note(&book, dto).unwrap();
    crate::app::lifecycle::set_note_lock(&book, &saved.id, LockMode::UnlockDelay).unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, &saved.id, true, &key).unwrap();

    let dto = editor_save_of_locked_note(&book, &saved.id, "secret v2", "secret v1", &key);
    let error = update_note(&book, dto).unwrap_err();
    assert!(matches!(error, CoreError::Locked(_)), "{error}");
    assert_eq!(stored_plaintext_body(&book, &saved.id, &key), "secret v1");
    assert!(list_commentary(&book, &saved.id, true).unwrap().is_empty());

    // A metadata-only save (plaintext body unchanged) still goes through and stays decryptable.
    let mut retitle = editor_save_of_locked_note(&book, &saved.id, "secret v1", "secret v1", &key);
    retitle.title = "Diary (renamed)".to_string();
    let retitled = update_note(&book, retitle).unwrap();
    assert_eq!(retitled.title, "Diary (renamed)");
    assert_eq!(stored_plaintext_body(&book, &saved.id, &key), "secret v1");
}

#[test]
fn saving_a_note_deleted_on_disk_is_refused_instead_of_recreating_it() {
    let (_dir, book) = book();
    let mut dto = create_note(&book, ObjectType::Note, "Gone", None).unwrap();
    dto.body = "v1".to_string();
    let saved = update_note(&book, dto).unwrap();
    let note_id = NoteId::parse(&saved.id).unwrap();
    let path = book.root.join(layout::note_filename(&note_id));
    std::fs::remove_file(&path).unwrap();

    let mut edit = saved.clone();
    edit.body = "autosave after sync deleted it".to_string();
    let error = update_note(&book, edit).unwrap_err();
    assert!(matches!(error, CoreError::NotFound(_)), "{error}");
    assert!(!path.exists(), "the deleted note must not be recreated");
}

#[test]
fn saving_over_an_unparseable_note_file_is_refused_and_leaves_the_file_untouched() {
    let (_dir, book) = book();
    let mut dto = create_note(&book, ObjectType::Note, "Conflicted", None).unwrap();
    dto.body = "v1".to_string();
    let saved = update_note(&book, dto).unwrap();
    let note_id = NoteId::parse(&saved.id).unwrap();
    let path = book.root.join(layout::note_filename(&note_id));
    let original = std::fs::read_to_string(&path).unwrap();
    // A git conflict marker inside the frontmatter: the id line still reads, the YAML does not.
    let conflicted = original.replacen(
        "\ntitle:",
        "\n<<<<<<< HEAD\ntitle: ours\n=======\ntitle: theirs\n>>>>>>> remote\ntitle:",
        1,
    );
    std::fs::write(&path, &conflicted).unwrap();
    assert!(book.store.read_note(&note_id).is_err());

    let mut edit = saved.clone();
    edit.body = "autosave".to_string();
    assert!(update_note(&book, edit).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), conflicted);
}

#[cfg(feature = "loro")]
mod loro_derived_replicas {
    use super::*;
    use crate::app::commentary::{apply_commentary, create_commentary, ApplyCommentaryOptions};
    use crate::crdt::{select_crdt_backend, ActorId};
    use crate::model::CommentaryKind;

    // Bodies carry no trailing newline: storage trims it on read, and a baseline that differs
    // from the disk body only by that newline would (correctly) take the stale-save path.
    fn save_with_baseline(book: &Book, dto: &NoteDto, body: &str) -> NoteDto {
        let mut edit = dto.clone();
        edit.baseline_body = Some(dto.body.clone());
        edit.body = body.to_string();
        update_note(book, edit).unwrap()
    }

    #[test]
    fn applying_a_proposal_after_a_later_edit_merges_both_changes() {
        let (_dir, book) = book();
        assert_eq!(book.config.sync.crdt_backend, crate::crdt::LORO_BACKEND);
        let created = create_note(&book, ObjectType::Note, "Essay", None).unwrap();
        let v1 = save_with_baseline(&book, &created, "Alpha.\n\nBeta.");

        let proposal = create_commentary(
            &book,
            &v1.id,
            CommentaryKind::Proposal,
            "Alpha revised.\n\nBeta.",
        )
        .unwrap();
        save_with_baseline(&book, &v1, "Alpha.\n\nBeta.\n\nGamma.");

        let applied =
            apply_commentary(&book, &proposal.id, ApplyCommentaryOptions::default()).unwrap();
        assert_eq!(applied.body, "Alpha revised.\n\nBeta.\n\nGamma.");
    }

    #[test]
    fn stale_save_keeps_the_live_sidecar_history_so_remote_edits_still_merge() {
        let (_dir, book) = book();
        let backend = select_crdt_backend(&book.config.sync);
        let created = create_note(&book, ObjectType::Note, "Shared", None).unwrap();
        let v1 = save_with_baseline(&book, &created, "Alpha.");
        // Window 1 saves twice (not stale), then a remote device picks up that sidecar and
        // edits on. Two saves give the device peer a history a text-rebuilt ancestor cannot match.
        let v2 = save_with_baseline(&book, &v1, "Alpha.\nBeta.");
        save_with_baseline(&book, &v2, "Alpha.\nBeta two.");
        let sidecar_path = layout::crdt_sidecar_path(&book.root, &NoteId::parse(&v1.id).unwrap());
        let synced_sidecar = std::fs::read(&sidecar_path).unwrap();
        let mut remote = backend
            .load_document(&ActorId::new("remote-device"), &synced_sidecar)
            .unwrap();
        remote.set_text("Alpha.\nBeta two.\nRemote.");

        // Window 2 still holds "Alpha.": a stale save that the CRDT folds together.
        let merged = save_with_baseline(&book, &v1, "Alpha.\nGamma.");
        assert!(merged.body.contains("Beta two.") && merged.body.contains("Gamma."));

        let actor = crate::sync::actor_id_for(&book.root).unwrap();
        let mut live = backend
            .load_document(&actor, &std::fs::read(&sidecar_path).unwrap())
            .unwrap();
        live.merge(&remote.snapshot().unwrap()).unwrap();
        let text = live.text();
        let mut lines: Vec<&str> = text.lines().collect();
        lines.sort_unstable();
        assert_eq!(
            lines,
            vec!["Alpha.", "Beta two.", "Gamma.", "Remote."],
            "{text:?}"
        );
    }
}
