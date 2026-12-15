//! When questions are deleted for the user: a PIN lock, a permanent deletion and the sweep after a
//! sync, over merges of any length, and when a question cannot be read or checked.

use super::cleanup::delete_open_questions_about_pin_locked_notes;
use super::tests::{ask, book, listed, merge, note, question_files, request};
use super::*;
use crate::app::commands::delete_note;
use crate::app::lifecycle::{purge_all_trash, request_deletion};
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::model::ObjectType;
use crate::storage::{layout, NoteStore};

#[test]
fn pin_locking_a_note_deletes_its_questions_and_only_those() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (first, second, third) = (note(&book, "A"), note(&book, "B"), note(&book, "C"));
    ask(&book, &first, &second);
    ask(&book, &second, &third);
    let kept = ask(&book, &third, &first);

    set_note_pin_locked(&book, &second, true, &key).unwrap();

    assert_eq!(question_files(&book).len(), 1);
    assert_eq!(listed(&book), vec![kept]);
    assert!(matches!(
        create_open_question(&book, request(&first, &second)),
        Err(CoreError::NotFound(_))
    ));
}

#[cfg(unix)]
#[test]
fn a_failed_pin_lock_keeps_the_questions() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    // Sidecars and questions live in subfolders, so only the note's own write fails.
    std::fs::create_dir_all(layout::crdt_dir(&book.root)).unwrap();
    std::fs::create_dir_all(layout::sync_dir(&book.root)).unwrap();
    crate::sync::actor_id_for(&book.root).unwrap();
    let set_mode =
        |mode| std::fs::set_permissions(&book.root, std::fs::Permissions::from_mode(mode)).unwrap();
    set_mode(0o555);
    let locked = set_note_pin_locked(&book, &second, true, &key);
    set_mode(0o755);

    assert!(locked.is_err());
    assert_eq!(listed(&book), vec![asked]);
}

#[test]
fn a_question_synced_in_about_a_locked_note_is_never_shown_and_then_removed() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    ask(&book, &first, &second);
    let path = question_files(&book).remove(0);
    let bytes = std::fs::read(&path).unwrap();
    set_note_pin_locked(&book, &second, true, &key).unwrap();
    // Another device still had the question and its copy wins over the deletion.
    std::fs::write(&path, bytes).unwrap();

    assert!(listed(&book).is_empty());
    assert_eq!(
        delete_open_questions_about_pin_locked_notes(&book).unwrap(),
        1
    );
    assert!(question_files(&book).is_empty());
}

#[test]
fn purging_or_deleting_a_note_deletes_its_questions() {
    let (_dir, book) = book();
    let (first, second, third) = (note(&book, "A"), note(&book, "B"), note(&book, "C"));
    ask(&book, &first, &second);
    ask(&book, &second, &third);
    ask(&book, &first, &third);

    request_deletion(&book, &second).unwrap();
    assert_eq!(
        question_files(&book).len(),
        3,
        "kept while it can be restored"
    );
    purge_all_trash(&book).unwrap();
    assert_eq!(question_files(&book).len(), 1);

    delete_note(&book, &third).unwrap();
    assert!(question_files(&book).is_empty());
}

/// A question about C, where C was merged into B and B into the live, public A.
fn question_about_a_note_merged_twice(book: &Book) -> (OpenQuestion, String, String) {
    let (other, c) = (note(book, "Other"), note(book, "C"));
    let (b, a) = (note(book, "B"), note(book, "A"));
    let asked = ask(book, &other, &c);
    merge(book, &c, &b);
    merge(book, &b, &a);
    (asked, b, a)
}

fn pin_lock_on_disk(book: &Book, id: &str, key: &crate::pinlock::BookKey) {
    let mut locked = book.store.read_note(&NoteId::parse(id).unwrap()).unwrap();
    crate::pinlock::encrypt_note(&mut locked, key).unwrap();
    book.save_note(&locked).unwrap();
}

#[test]
fn locking_a_note_in_the_middle_of_a_merge_chain_deletes_the_question_at_its_start() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (_, middle, _) = question_about_a_note_merged_twice(&book);
    set_note_pin_locked(&book, &middle, true, &key).unwrap();
    assert!(question_files(&book).is_empty());
}

#[test]
fn the_sweep_finds_a_locked_note_anywhere_in_a_merge_chain_even_from_a_damaged_question() {
    for damage_the_file in [false, true] {
        let (_dir, book) = book();
        let key = set_book_pin(&book, "1234", None).unwrap();
        let (_, middle, _) = question_about_a_note_merged_twice(&book);
        if damage_the_file {
            let path = question_files(&book).remove(0);
            let contents = std::fs::read_to_string(&path).unwrap();
            std::fs::write(&path, &contents[..contents.len() - 5]).unwrap();
        }
        pin_lock_on_disk(&book, &middle, &key);
        assert_eq!(
            delete_open_questions_about_pin_locked_notes(&book).unwrap(),
            1
        );
    }
}

#[test]
fn the_sweep_keeps_a_question_whose_note_has_not_arrived() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    ask(&book, &first, &second);
    std::fs::remove_file(
        book.root
            .join(layout::note_filename(&NoteId::parse(&second).unwrap())),
    )
    .unwrap();
    book.store.refresh().unwrap();
    assert!(listed(&book).is_empty());
    assert_eq!(
        delete_open_questions_about_pin_locked_notes(&book).unwrap(),
        0
    );
    assert_eq!(question_files(&book).len(), 1);
}

#[test]
fn every_permanent_deletion_keeps_the_questions_of_a_publicly_merged_note() {
    for delete in [
        (|book: &Book, _: &str| drop(purge_all_trash(book).unwrap())) as fn(&Book, &str),
        |book, id| delete_note(book, id).unwrap(),
    ] {
        let (_dir, book) = book();
        let (asked, middle, last) = question_about_a_note_merged_twice(&book);
        delete(&book, &middle);
        let question = listed(&book).remove(0);
        assert_eq!((question.id, question.second.note_id), (asked.id, last));
    }
}

#[test]
fn deleting_a_merged_picture_keeps_its_questions_through_a_redirect() {
    let (_dir, book) = book();
    let (first, target) = (note(&book, "A"), note(&book, "Target"));
    let mut picture = book.new_note(ObjectType::Picture, "Bench photo").unwrap();
    let asked = ask(&book, &first, picture.id.as_str());
    picture.metadata.lifecycle.merged_into = Some(NoteId::parse(&target).unwrap());
    book.save_note(&picture).unwrap();

    crate::app::lifecycle::delete_image_object_now(&book, picture.id.as_str()).unwrap();
    let question = listed(&book).remove(0);
    assert_eq!((question.id, question.second.note_id), (asked.id, target));
}

#[cfg(unix)]
#[test]
fn an_unreadable_question_is_left_out_of_the_list_and_refuses_a_pin_lock_before_any_write() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    ask(&book, &first, &second);
    let unreadable = question_files(&book).remove(0);
    let readable = ask(&book, &second, &first);
    let set_mode = |mode| {
        std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(mode)).unwrap()
    };
    set_mode(0o000);
    let shown = listed(&book);
    let locked = set_note_pin_locked(&book, &second, true, &key);
    set_mode(0o644);

    assert_eq!(shown, vec![readable]);
    let message = locked.unwrap_err().to_string();
    assert!(message.contains("was not locked"), "{message}");
    assert_eq!(question_files(&book).len(), 2);
    set_note_pin_locked(&book, &second, true, &key).unwrap();
    assert!(question_files(&book).is_empty());
}

/// A folder entry whose file cannot be found is what a question deleted mid-read looks like.
#[cfg(unix)]
#[test]
fn a_question_that_disappears_while_being_read_is_absent() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    let gone = layout::open_questions_dir(&book.root).join("01jf0000000000000000000009.json");
    std::os::unix::fs::symlink(book.root.join("no-such-file"), gone).unwrap();
    assert_eq!(listed(&book), vec![asked]);
    set_note_pin_locked(&book, &second, true, &key).unwrap();
    assert!(listed(&book).is_empty());
}

#[test]
fn a_question_synced_in_after_the_lock_is_deleted_on_every_device() {
    let dir = tempfile::tempdir().unwrap();
    let remote = dir.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let sync = |book: &Book| {
        let remote = remote.to_str().unwrap();
        crate::app::sync::sync_to_local_folder(book, remote, Default::default()).unwrap()
    };
    let locking_device = Book::create(dir.path().join("one"), "Shared").unwrap();
    let key = set_book_pin(&locking_device, "1234", None).unwrap();
    let (first, second) = (note(&locking_device, "A"), note(&locking_device, "B"));
    sync(&locking_device);
    let asking_device = Book::create(dir.path().join("two"), "Shared").unwrap();
    sync(&asking_device);

    ask(&asking_device, &first, &second);
    sync(&asking_device);
    set_note_pin_locked(&locking_device, &second, true, &key).unwrap();
    let report = sync(&locking_device);
    assert!(
        report
            .pulled
            .iter()
            .any(|path| path.contains("open_questions")),
        "precondition: the question arrived after the lock: {report:?}"
    );
    assert!(question_files(&locking_device).is_empty());

    sync(&locking_device);
    sync(&asking_device);
    assert!(question_files(&asking_device).is_empty());
    assert!(
        !std::fs::read_dir(layout::open_questions_dir(&remote))
            .is_ok_and(|mut entries| entries.next().is_some()),
        "the deletion reached the sync folder"
    );
}

#[test]
fn damaged_files_are_skipped_but_still_removed_when_they_name_a_locked_note() {
    let (_dir, book) = book();
    let key = set_book_pin(&book, "1234", None).unwrap();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    let directory = layout::open_questions_dir(&book.root);
    let damaged = directory.join("01jf0000000000000000000009.json");
    std::fs::write(&damaged, format!("{{ \"notes\": \"{second}\", \"tex")).unwrap();
    let unrelated = directory.join("notes.txt");
    std::fs::write(&unrelated, "nothing to see").unwrap();
    assert_eq!(listed(&book), vec![asked]);

    set_note_pin_locked(&book, &second, true, &key).unwrap();
    assert_eq!(question_files(&book), vec![unrelated]);
}
