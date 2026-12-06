//! Git hazard regressions: a book nested in an enclosing repository, commits during an unresolved
//! merge, and private notes still carried by the branch.

use super::test_support::{
    book_in_own_repository, git_is_installed, git_stdout, head_files, init_repository,
    tracked_files,
};
use super::*;
use crate::model::ObjectType;

fn saved_note(book: &Book, title: &str, body: &str) -> crate::model::Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.into();
    book.save_note(&note).unwrap();
    note
}

#[test]
fn book_nested_in_an_enclosing_repository_is_refused() {
    if !git_is_installed() {
        return;
    }
    let outer = tempfile::tempdir().unwrap();
    init_repository(outer.path());
    std::fs::write(outer.path().join("unrelated.txt"), "outer work").unwrap();
    git_stdout(outer.path(), &["add", "unrelated.txt"]);
    let book = Book::create(outer.path().join("book"), "B").unwrap();
    let note = saved_note(&book, "Note", "body");

    let status = git_status_with_bin(&book, "git").unwrap();
    assert!(!status.is_repository);
    assert!(
        status
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("inside the git repository"),
        "got: {:?}",
        status.error
    );

    let error =
        git_stage_commit_with_bin(&book, "git", &[layout::note_filename(&note.id)], "snapshot")
            .unwrap_err()
            .to_string();
    assert!(error.contains("inside the git repository"), "got: {error}");
    assert!(git_push_with_bin(&book, "git").is_err());
    // Nothing was committed into the enclosing repository.
    assert!(!head_exists(outer.path(), "git").unwrap());
}

#[test]
fn commit_is_refused_while_a_merge_conflict_is_unresolved() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let note = saved_note(&book, "Shared", "base");
    let note_file = layout::note_filename(&note.id);
    git_stdout(&book.root, &["add", "--", &note_file, ".gitignore"]);
    git_stdout(&book.root, &["commit", "-q", "-m", "base"]);
    git_stdout(&book.root, &["checkout", "-q", "-b", "other"]);
    std::fs::write(book.root.join(&note_file), "theirs\n").unwrap();
    git_stdout(&book.root, &["commit", "-q", "-am", "theirs"]);
    git_stdout(&book.root, &["checkout", "-q", "main"]);
    std::fs::write(book.root.join(&note_file), "ours\n").unwrap();
    git_stdout(&book.root, &["commit", "-q", "-am", "ours"]);
    let merge = run_git(&book.root, "git", &["merge", "other"]).unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    let head_before = git_stdout(&book.root, &["rev-parse", "HEAD"]);

    let status = git_status_with_bin(&book, "git").unwrap();
    let conflicted = status
        .changed_files
        .iter()
        .find(|file| file.path == note_file)
        .expect("conflicted file listed");
    assert_eq!(conflicted.status, "UU");
    assert!(!conflicted.stage_by_default);

    let error = git_stage_commit_with_bin(&book, "git", std::slice::from_ref(&note_file), "merge")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unmerged"), "got: {error}");
    assert_eq!(git_stdout(&book.root, &["rev-parse", "HEAD"]), head_before);
}

#[test]
fn note_committed_before_private_is_removed_by_the_next_commit_and_push_still_refuses_its_commit() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let diary = saved_note(&book, "Diary", "PRIVATE-SENTINEL");
    let diary_file = layout::note_filename(&diary.id);
    git_stdout(&book.root, &["add", "--", &diary_file, ".gitignore"]);
    git_stdout(&book.root, &["commit", "-q", "-m", "first"]);

    crate::app::lifecycle::set_note_private(&book, diary.id.as_str(), true).unwrap();

    // Push refreshes first (untracking the note) but the branch still carries it.
    let error = git_push_with_bin(&book, "git").unwrap_err().to_string();
    assert!(error.contains("refusing to push"), "got: {error}");
    assert!(error.contains(&diary_file), "got: {error}");
    assert!(!tracked_files(&book.root).contains(&diary_file));

    // A commit with nothing else selected records the removal.
    git_stage_commit_with_bin(&book, "git", &[], "drop private note").unwrap();
    assert!(!head_files(&book.root).contains(&diary_file));
    assert!(book.root.join(&diary_file).is_file());
    // The earlier unpushed commit still carries the note, so push keeps refusing it.
    let error = git_push_with_bin(&book, "git").unwrap_err().to_string();
    assert!(error.contains("refusing to push"), "got: {error}");
    assert!(
        error.contains("\"first\""),
        "names the carrying commit: {error}"
    );
}

#[test]
fn commit_does_not_re_track_an_untracked_private_note_when_other_paths_are_selected() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let diary = saved_note(&book, "Diary", "secret");
    let public = saved_note(&book, "Public", "v1");
    let diary_file = layout::note_filename(&diary.id);
    let public_file = layout::note_filename(&public.id);
    git_stdout(&book.root, &["add", "--", &diary_file, &public_file]);
    git_stdout(&book.root, &["commit", "-q", "-m", "first"]);

    crate::app::lifecycle::set_note_private(&book, diary.id.as_str(), true).unwrap();
    let mut public = public;
    public.body = "v2".into();
    book.save_note(&public).unwrap();

    git_stage_commit_with_bin(
        &book,
        "git",
        &[public_file.clone(), diary_file.clone()],
        "edit",
    )
    .unwrap();
    let head = head_files(&book.root);
    assert!(head.contains(&public_file));
    assert!(!head.contains(&diary_file), "head: {head:?}");
}
