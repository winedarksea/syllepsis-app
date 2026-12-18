//! `task_list`, `completion_log` and the reopen rule through the real save paths.

use chrono::NaiveDate;

use super::*;
use crate::app::commands::{create_note, set_note_workflow_status, update_note};
use crate::app::lifecycle::{
    request_deletion, set_category_hide_tagged_notes, set_note_archived, set_note_hidden,
};
use crate::app::NoteDto;
use crate::id::NoteId;
use crate::model::{ClassificationKind, NoteStatus, ObjectType};
use crate::storage::layout;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Tasks").unwrap();
    (dir, book)
}

fn date(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

/// A saved note with this title, body, kind and categories (no status).
fn saved_note(
    book: &Book,
    title: &str,
    body: &str,
    kind: ClassificationKind,
    categories: &[&str],
) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.to_string();
    note.metadata.classification.kind = kind;
    note.categories = categories.iter().map(|name| name.to_string()).collect();
    update_note(book, note).unwrap()
}

fn titles(tasks: &[TaskEntry]) -> Vec<&str> {
    tasks.iter().map(|task| task.title.as_str()).collect()
}

#[test]
fn task_list_holds_todos_and_status_notes_but_not_plain_or_hidden_notes() {
    let (_dir, book) = book();
    saved_note(&book, "plain", "", ClassificationKind::Note, &[]);
    let todo = saved_note(
        &book,
        "buy rope",
        "- [x] measure\n- [ ] buy\n",
        ClassificationKind::Todo,
        &[],
    );
    let with_status = saved_note(&book, "draft ch 3", "", ClassificationKind::Note, &[]);
    set_note_workflow_status(
        &book,
        &with_status.id,
        Some(NoteStatus::Active),
        "2026-07-01",
    )
    .unwrap();
    let hidden = saved_note(&book, "secret todo", "", ClassificationKind::Todo, &[]);
    set_note_hidden(&book, &hidden.id, true).unwrap();
    saved_note(
        &book,
        "diary todo",
        "",
        ClassificationKind::Todo,
        &["diary"],
    );
    set_category_hide_tagged_notes(&book, "diary", true).unwrap();

    let tasks = task_list(&book, "2026-07-02").unwrap();

    let mut listed = titles(&tasks);
    listed.sort();
    assert_eq!(listed, vec!["buy rope", "draft ch 3"]);
    let rope = tasks.iter().find(|task| task.id == todo.id).unwrap();
    assert_eq!(rope.kind, ClassificationKind::Todo);
    assert_eq!(rope.status, None);
    assert_eq!(
        rope.progress,
        Some(crate::markdown::ChecklistProgress { done: 1, total: 2 })
    );
    assert_eq!(rope.next_open_item.as_deref(), Some("buy"));
    let draft = tasks.iter().find(|task| task.id == with_status.id).unwrap();
    assert_eq!(draft.started, Some(date(7, 1)));
    assert_eq!(draft.progress, None);
}

#[test]
fn task_list_titles_an_untitled_todo_by_its_first_line() {
    let (_dir, book) = book();
    saved_note(
        &book,
        "",
        "- [ ] email the editor\n",
        ClassificationKind::Todo,
        &[],
    );
    let tasks = task_list(&book, "2026-07-02").unwrap();
    assert_eq!(titles(&tasks), vec!["email the editor"]);
}

#[test]
fn task_list_marks_aged_out_from_the_todo_archive_setting_without_writing_notes() {
    let (_dir, mut book) = book();
    book.config.cleanup.todo_archive_days = 3;
    let old = saved_note(&book, "old", "", ClassificationKind::Todo, &[]);
    let recent = saved_note(&book, "recent", "", ClassificationKind::Todo, &[]);
    set_note_workflow_status(&book, &old.id, Some(NoteStatus::Done), "2026-07-01").unwrap();
    set_note_workflow_status(&book, &recent.id, Some(NoteStatus::Done), "2026-07-03").unwrap();
    let old_note_path = book
        .root
        .join(layout::note_filename(&NoteId::parse(&old.id).unwrap()));
    let old_file_before = std::fs::read(&old_note_path).unwrap();

    let tasks = task_list(&book, "2026-07-04").unwrap();

    let aged_out = |id: &str| tasks.iter().find(|task| task.id == id).unwrap().aged_out;
    assert!(aged_out(&old.id));
    assert!(!aged_out(&recent.id));
    let old_file_after = std::fs::read(&old_note_path).unwrap();
    assert_eq!(old_file_before, old_file_after);
}

#[test]
fn reopening_a_done_task_clears_completed_from_the_board_and_from_an_editor_save() {
    let (_dir, book) = book();
    let task = saved_note(&book, "fix gate", "", ClassificationKind::Todo, &[]);
    set_note_workflow_status(&book, &task.id, Some(NoteStatus::Done), "2026-07-01").unwrap();
    let reopened =
        set_note_workflow_status(&book, &task.id, Some(NoteStatus::Open), "2026-07-02").unwrap();
    assert!(reopened.metadata.dates.completed.is_none());

    let done =
        set_note_workflow_status(&book, &task.id, Some(NoteStatus::Done), "2026-07-03").unwrap();
    assert_eq!(
        done.metadata.dates.completed.as_ref().unwrap().date,
        Some(date(7, 3))
    );
    let mut edited = done.clone();
    edited.metadata.status = Some(NoteStatus::Active);
    let saved = update_note(&book, edited).unwrap();
    assert_eq!(saved.metadata.status, Some(NoteStatus::Active));
    assert!(saved.metadata.dates.completed.is_none());
}

#[test]
fn completion_log_groups_done_by_day_newest_first_and_lists_cancelled_apart() {
    let (_dir, book) = book();
    let finish = |title: &str, status: NoteStatus, on: &str| {
        let note = saved_note(&book, title, "", ClassificationKind::Todo, &[]);
        set_note_workflow_status(&book, &note.id, Some(status), on).unwrap();
    };
    finish("b second on the first", NoteStatus::Done, "2026-07-01");
    finish("a first on the first", NoteStatus::Done, "2026-07-01");
    finish("later", NoteStatus::Done, "2026-07-05");
    finish("dropped", NoteStatus::Cancelled, "2026-07-02");
    saved_note(&book, "still open", "", ClassificationKind::Todo, &[]);
    let undated = saved_note(&book, "done elsewhere", "", ClassificationKind::Todo, &[]);
    let mut undated_done = undated.clone();
    undated_done.metadata.status = Some(NoteStatus::Done);
    update_note(&book, undated_done).unwrap();

    let log = completion_log(&book, "2026-07-06", false).unwrap();

    let days: Vec<(NaiveDate, Vec<&str>)> = log
        .days
        .iter()
        .map(|day| (day.date, titles(&day.tasks)))
        .collect();
    assert_eq!(
        days,
        vec![
            (date(7, 5), vec!["later"]),
            (
                date(7, 1),
                vec!["a first on the first", "b second on the first"]
            ),
        ]
    );
    assert_eq!(titles(&log.cancelled), vec!["dropped"]);
    assert_eq!(titles(&log.done_without_date), vec!["done elsewhere"]);
}

/// Done tasks: "kept" plain, "archived" archived, "archived and hidden" both, "archived in
/// trash" archived then marked for deletion, and "archived diary" archived in a category that hides
/// its notes.
fn book_with_archived_done_tasks() -> (tempfile::TempDir, Book) {
    let (dir, book) = book();
    let done = |title: &str, categories: &[&str]| {
        let note = saved_note(&book, title, "", ClassificationKind::Todo, categories);
        set_note_workflow_status(&book, &note.id, Some(NoteStatus::Done), "2026-07-01").unwrap();
        note.id
    };
    done("kept", &[]);
    let archived = done("archived", &[]);
    set_note_archived(&book, &archived, true).unwrap();
    let archived_hidden = done("archived and hidden", &[]);
    set_note_archived(&book, &archived_hidden, true).unwrap();
    set_note_hidden(&book, &archived_hidden, true).unwrap();
    let archived_trashed = done("archived in trash", &[]);
    set_note_archived(&book, &archived_trashed, true).unwrap();
    request_deletion(&book, &archived_trashed).unwrap();
    let archived_diary = done("archived diary", &["diary"]);
    set_note_archived(&book, &archived_diary, true).unwrap();
    set_category_hide_tagged_notes(&book, "diary", true).unwrap();
    (dir, book)
}

fn logged_done_titles(log: &CompletionLog) -> Vec<(&str, bool)> {
    let mut logged: Vec<(&str, bool)> = log
        .days
        .iter()
        .flat_map(|day| &day.tasks)
        .map(|task| (task.title.as_str(), task.archived))
        .collect();
    logged.sort();
    logged
}

#[test]
fn completion_log_leaves_archived_tasks_out_by_default() {
    let (_dir, book) = book_with_archived_done_tasks();
    let log = completion_log(&book, "2026-07-02", false).unwrap();
    assert_eq!(logged_done_titles(&log), vec![("kept", false)]);
    let history_titles: Vec<&str> = log.history[0]
        .events
        .iter()
        .map(|event| event.title.as_str())
        .collect();
    assert_eq!(history_titles, vec!["kept"]);
}

#[test]
fn completion_log_adds_archived_tasks_on_request_but_never_hidden_or_trashed_ones() {
    let (_dir, book) = book_with_archived_done_tasks();
    let log = completion_log(&book, "2026-07-02", true).unwrap();
    assert_eq!(
        logged_done_titles(&log),
        vec![("archived", true), ("kept", false)]
    );
    let history: Vec<(&str, bool)> = log.history[0]
        .events
        .iter()
        .map(|event| (event.title.as_str(), event.archived))
        .collect();
    assert_eq!(history, vec![("archived", true), ("kept", false)]);
}

#[test]
fn task_list_rejects_a_malformed_local_date() {
    let (_dir, book) = book();
    assert!(task_list(&book, "yesterday").is_err());
}

#[test]
fn task_list_all_notes_scope_adds_plain_notes_but_still_drops_hidden_ones() {
    let (_dir, book) = book();
    saved_note(&book, "plain", "", ClassificationKind::Note, &[]);
    saved_note(&book, "buy rope", "", ClassificationKind::Todo, &[]);
    let hidden = saved_note(&book, "secret plain", "", ClassificationKind::Note, &[]);
    set_note_hidden(&book, &hidden.id, true).unwrap();

    let mut all_notes =
        titles(&task_list_in_scope(&book, "2026-07-02", TaskListScope::AllNotes).unwrap())
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
    all_notes.sort();
    assert_eq!(all_notes, vec!["buy rope", "plain"]);
    let tasks_only = task_list_in_scope(&book, "2026-07-02", TaskListScope::default()).unwrap();
    assert_eq!(titles(&tasks_only), vec!["buy rope"]);
}
