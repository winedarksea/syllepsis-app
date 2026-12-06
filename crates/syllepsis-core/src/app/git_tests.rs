use super::test_support::{book_in_own_repository, tracked_files};
use super::*;
use crate::model::ObjectType;

#[test]
fn unavailable_git_reports_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path().join("b"), "B").unwrap();
    let status = git_status_with_bin(&book, "definitely-not-git").unwrap();
    assert!(!status.available);
    assert!(status.error.unwrap().contains("run git"));
}

#[test]
fn selected_note_files_are_committed() {
    let Some((_dir, book)) = book_in_own_repository() else {
        return;
    };
    let mut note = book.new_note(ObjectType::Note, "public").unwrap();
    note.body = "body".into();
    book.save_note(&note).unwrap();
    let private = book.new_note(ObjectType::Note, "private").unwrap();
    crate::app::lifecycle::set_note_private(&book, private.id.as_str(), true).unwrap();

    let report = git_stage_commit_with_bin(
        &book,
        "git",
        &[
            layout::note_filename(&note.id),
            layout::note_filename(&private.id),
        ],
        "snapshot",
    )
    .unwrap();

    assert!(report.stdout.contains("snapshot") || report.stderr.is_empty());
    let tracked = tracked_files(&book.root);
    assert!(tracked.contains(&layout::note_filename(&note.id)));
    assert!(!tracked.contains(&layout::note_filename(&private.id)));
}

#[test]
fn unmerged_status_codes_are_never_staged_by_default() {
    let status = "UU note-a.md\nAA note-b.md\nDU note-c.md\n M note-d.md\n";
    let files = parse_status(status, &[]);
    let staged: Vec<&str> = files
        .iter()
        .filter(|file| file.stage_by_default)
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(staged, vec!["note-d.md"]);
    assert_eq!(files[0].status, "UU");
}
