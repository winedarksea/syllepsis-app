//! Open questions: the round trip, what each privacy or lifecycle change does to them, merges,
//! damaged and conflicting files, and that the two notes are never written.

use super::*;
use crate::app::commands::{
    create_note_with_options, delete_note, merge_notes, CreateNoteOptions, MergeNotesRequest,
};
use crate::app::lifecycle::{
    purge_all_trash, request_deletion, restore_note, set_category_hide_tagged_notes,
    set_note_exclude_from_search, set_note_hidden,
};
use crate::model::ObjectType;
use crate::storage::{layout, NoteStore};

const QUESTION: &str = "Did the mounting hardware change between these sessions?";

pub(super) fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Questions").unwrap();
    (dir, book)
}

pub(super) fn note(book: &Book, title: &str) -> String {
    let options = CreateNoteOptions {
        body: Some(format!("{title} body\n")),
        ..CreateNoteOptions::default()
    };
    create_note_with_options(book, ObjectType::Note, title, None, options)
        .unwrap()
        .id
}

pub(super) fn request(first: &str, second: &str) -> CreateOpenQuestionRequest {
    CreateOpenQuestionRequest {
        first: OpenQuestionSideRequest {
            note_id: first.to_string(),
            heading_slug: Some("trial-14".to_string()),
        },
        second: OpenQuestionSideRequest {
            note_id: second.to_string(),
            heading_slug: Some("  ".to_string()),
        },
        text: format!("  {QUESTION}\n"),
    }
}

pub(super) fn ask(book: &Book, first: &str, second: &str) -> OpenQuestion {
    create_open_question(book, request(first, second)).unwrap()
}

pub(super) fn listed(book: &Book) -> Vec<OpenQuestion> {
    list_open_questions(book).unwrap()
}

pub(super) fn question_files(book: &Book) -> Vec<std::path::PathBuf> {
    match std::fs::read_dir(layout::open_questions_dir(&book.root)) {
        Ok(entries) => entries.map(|entry| entry.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

pub(super) fn merge(book: &Book, source: &str, target: &str) {
    merge_notes(
        book,
        MergeNotesRequest {
            target_note_id: target.to_string(),
            source_note_ids: vec![source.to_string()],
        },
    )
    .unwrap();
}

#[test]
fn a_question_is_saved_reworded_resolved_reopened_and_deleted_without_touching_its_notes() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "Setup 2021"), note(&book, "Bench log"));
    let notes_before = book.store.read_all_notes().unwrap();

    let asked = ask(&book, &first, &second);
    assert_eq!(asked.text, QUESTION);
    assert_eq!(asked.first.note_id, first);
    assert_eq!(asked.first.title, "Setup 2021");
    assert_eq!(asked.first.heading_slug.as_deref(), Some("trial-14"));
    assert_eq!(asked.second.heading_slug, None);
    assert_eq!(listed(&book), vec![asked.clone()]);

    let reworded = update_open_question_text(&book, &asked.id, "Which is right?").unwrap();
    assert_eq!(reworded.created_at, asked.created_at);
    assert!(reworded.updated_at > asked.updated_at);
    let resolved = resolve_open_question(&book, &asked.id).unwrap();
    assert!(resolved.resolved_at.is_some());
    assert_eq!(resolve_open_question(&book, &asked.id).unwrap(), resolved);
    assert_eq!(listed(&book), vec![resolved]);
    let reopened = reopen_open_question(&book, &asked.id).unwrap();
    assert_eq!(reopened.resolved_at, None);
    assert_eq!(reopened.text, "Which is right?");

    delete_open_question(&book, &asked.id).unwrap();
    assert!(listed(&book).is_empty());
    assert!(matches!(
        resolve_open_question(&book, &asked.id),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(book.store.read_all_notes().unwrap(), notes_before);
}

#[test]
fn blank_oversized_and_one_note_questions_are_refused() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "One"), note(&book, "Two"));
    let with_text = |text: String| CreateOpenQuestionRequest {
        text,
        ..request(&first, &second)
    };
    assert!(create_open_question(&book, with_text(" \n".into())).is_err());
    let oversized = "é".repeat(OPEN_QUESTION_TEXT_MAX_CHARS + 1);
    assert!(create_open_question(&book, with_text(oversized)).is_err());
    assert!(create_open_question(&book, request(&first, &first)).is_err());
    for hostile_id in ["../../note", "", "not-a-question"] {
        assert!(delete_open_question(&book, hostile_id).is_err());
    }
    assert!(question_files(&book).is_empty());
}

/// Make a note unavailable, check its question vanished from every command but not from disk,
/// then undo it and check the question is back.
fn assert_question_hides_and_returns(
    hide: impl FnOnce(&Book, &str),
    show_again: impl FnOnce(&Book, &str),
) {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "Plain"), note(&book, "Private"));
    let asked = ask(&book, &first, &second);

    hide(&book, &second);
    assert!(listed(&book).is_empty());
    for refused in [
        update_open_question_text(&book, &asked.id, "leak?").map(|_| ()),
        resolve_open_question(&book, &asked.id).map(|_| ()),
        reopen_open_question(&book, &asked.id).map(|_| ()),
        delete_open_question(&book, &asked.id),
        create_open_question(&book, request(&first, &second)).map(|_| ()),
    ] {
        let error = refused.unwrap_err();
        assert!(matches!(error, CoreError::NotFound(_)), "{error}");
        assert!(!error.to_string().contains(QUESTION));
    }
    assert_eq!(question_files(&book).len(), 1);

    show_again(&book, &second);
    assert_eq!(listed(&book), vec![asked]);
}

#[test]
fn a_question_is_withheld_while_a_note_is_hidden_excluded_or_trashed_and_returns_after() {
    assert_question_hides_and_returns(
        |book, id| drop(set_note_hidden(book, id, true).unwrap()),
        |book, id| drop(set_note_hidden(book, id, false).unwrap()),
    );
    assert_question_hides_and_returns(
        |book, id| drop(set_note_exclude_from_search(book, id, true).unwrap()),
        |book, id| drop(set_note_exclude_from_search(book, id, false).unwrap()),
    );
    assert_question_hides_and_returns(
        |book, id| drop(request_deletion(book, id).unwrap()),
        |book, id| drop(restore_note(book, id).unwrap()),
    );
}

#[test]
fn a_question_is_withheld_when_a_category_hides_its_note() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "Plain"), note(&book, "Tagged #diary"));
    let mut tagged = crate::app::commands::get_note(&book, &second).unwrap();
    tagged.categories = vec!["diary".to_string()];
    crate::app::commands::update_note(&book, tagged).unwrap();
    ask(&book, &first, &second);
    set_category_hide_tagged_notes(&book, "diary", true).unwrap();
    assert!(listed(&book).is_empty());
    assert_eq!(question_files(&book).len(), 1);
}

#[test]
fn a_question_follows_its_note_through_a_merge_and_the_purge_of_the_merged_note() {
    let (_dir, book) = book();
    let (first, second, target) = (note(&book, "A"), note(&book, "B"), note(&book, "Target"));
    ask(&book, &first, &second);
    merge(&book, &second, &target);

    let followed = listed(&book).remove(0);
    assert_eq!(followed.text, QUESTION);
    assert_eq!(followed.second.note_id, target);
    assert_eq!(
        followed.second.merged_from_note_id.as_deref(),
        Some(second.as_str())
    );
    purge_all_trash(&book).unwrap();
    assert_eq!(listed(&book), vec![followed]);

    // The target now holds the text the question was about, so deleting it ends the question.
    delete_note(&book, &target).unwrap();
    assert!(question_files(&book).is_empty());
}

#[test]
fn merging_the_two_notes_together_keeps_the_question_open_on_the_merged_note() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    merge(&book, &second, &first);

    let question = resolve_open_question(&book, &asked.id).unwrap();
    assert_eq!(question.first.note_id, first);
    assert_eq!(question.second.note_id, first);
}

#[test]
fn a_merge_out_of_a_private_note_does_not_reveal_where_its_text_went() {
    let (_dir, book) = book();
    let (first, second, target) = (note(&book, "A"), note(&book, "B"), note(&book, "Target"));
    ask(&book, &first, &second);
    merge(&book, &second, &target);
    let mut private_source = book
        .store
        .read_note(&NoteId::parse(&second).unwrap())
        .unwrap();
    private_source.metadata.lifecycle.hidden = true;
    book.save_note(&private_source).unwrap();

    assert!(listed(&book).is_empty());
    purge_all_trash(&book).unwrap();
    assert!(question_files(&book).is_empty(), "it could never be shown");
}

#[test]
fn a_sync_conflict_copy_shows_as_its_own_question() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    let path = question_files(&book).remove(0);
    let copy_id = format!("{}.conflict-1a2b3c4d", asked.id);
    std::fs::copy(&path, path.with_file_name(format!("{copy_id}.json"))).unwrap();

    let mut ids: Vec<String> = listed(&book).into_iter().map(|one| one.id).collect();
    ids.sort();
    assert_eq!(ids, vec![asked.id.clone(), copy_id.clone()]);
    delete_open_question(&book, &copy_id).unwrap();
    assert_eq!(listed(&book), vec![asked]);
}

#[test]
fn a_rewrite_keeps_keys_a_newer_build_added() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    let path = question_files(&book).remove(0);
    let mut contents: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    contents["assignee"] = "sam".into();
    std::fs::write(&path, contents.to_string()).unwrap();

    resolve_open_question(&book, &asked.id).unwrap();
    let rewritten: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(rewritten["assignee"], "sam");
}

#[test]
fn git_publish_withholds_question_files() {
    let (_dir, book) = book();
    let (first, second) = (note(&book, "A"), note(&book, "B"));
    let asked = ask(&book, &first, &second);
    let withheld = crate::app::git::privacy::git_withheld_paths(&book, "publish").unwrap();
    assert!(withheld.contains(&format!("_review/open_questions/{}.json", asked.id)));
}
