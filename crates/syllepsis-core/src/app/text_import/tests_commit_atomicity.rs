//! Regression tests: a text-import commit either writes nothing (validation failure) or reports
//! exactly which items reached disk (I/O failure), so retrying never duplicates notes; and an
//! unreadable existing category is never replaced with a blank one.

use super::commit::commit_with_note_saver;
use super::*;
use crate::error::CoreError;
use crate::storage::layout::categories_dir;
use crate::storage::{Book, NoteStore};
use tempfile::tempdir;

fn new_book(dir: &tempfile::TempDir) -> Book {
    Book::create(dir.path().join("book"), "Book").unwrap()
}

fn plain_item(body: &str) -> TextImportPreviewItem {
    TextImportPreviewItem {
        index: 0,
        title: body.to_string(),
        body: body.to_string(),
        block_kind: TextImportBlockKind::Paragraph,
        category_context: None,
        intended_prior: None,
        warnings: Vec::new(),
        categories: Vec::new(),
        parent_index: None,
        depth: 0,
        page_start: None,
        page_end: None,
    }
}

fn unsorted_request(items: Vec<TextImportPreviewItem>) -> TextImportCommitRequest {
    TextImportCommitRequest {
        items,
        categories: Vec::new(),
        placement: TextImportPlacement::Unsorted,
        frontmatter: None,
        origin: None,
        keep_as_reference: false,
    }
}

fn category_file_names(book: &Book) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(categories_dir(&book.root)) else {
        return Vec::new();
    };
    entries
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn hostile_item_category_rejects_the_commit_before_any_note_is_saved() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let mut hostile = plain_item("Second note.");
    hostile.categories = vec!["a/b".to_string()];
    let mut request = unsorted_request(vec![plain_item("First note."), hostile]);
    request.categories = vec![TextImportCategoryPreview {
        name: "fine".to_string(),
        long_name: "Fine".to_string(),
        heading_level: 1,
    }];

    let error = commit_text_import(&book, request).unwrap_err();

    assert!(error.to_string().contains("a/b"), "error names it: {error}");
    assert!(book.store.note_ids().unwrap().is_empty());
    assert!(
        category_file_names(&book).is_empty(),
        "no category written either"
    );
}

#[test]
fn hostile_preview_category_rejects_the_commit_before_any_write() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let mut request = unsorted_request(vec![plain_item("Only note.")]);
    request.categories = vec![TextImportCategoryPreview {
        name: "..".to_string(),
        long_name: "Parent".to_string(),
        heading_level: 1,
    }];

    assert!(commit_text_import(&book, request).is_err());
    assert!(book.store.note_ids().unwrap().is_empty());
}

#[test]
fn invalid_after_note_anchor_rejects_the_commit_before_any_write() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let mut item = plain_item("Only note.");
    item.categories = vec!["would-be-created".to_string()];
    let mut request = unsorted_request(vec![item]);
    request.placement = TextImportPlacement::AfterNote {
        note_id: "not a note id".to_string(),
    };

    assert!(commit_text_import(&book, request).is_err());
    assert!(book.store.note_ids().unwrap().is_empty());
    assert!(category_file_names(&book).is_empty());
}

#[test]
fn unreadable_existing_category_is_not_replaced_and_nothing_is_saved() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let category_path = categories_dir(&book.root).join("kept.md");
    std::fs::create_dir_all(category_path.parent().unwrap()).unwrap();
    // Not parseable as a category: the read fails with something other than NotFound.
    let damaged_contents = "---\nname: kept\nparent: [unclosed\n---\n";
    std::fs::write(&category_path, damaged_contents).unwrap();
    let mut item = plain_item("Note in kept.");
    item.categories = vec!["kept".to_string()];

    let error = commit_text_import(&book, unsorted_request(vec![item])).unwrap_err();

    assert!(
        error.to_string().contains("kept"),
        "error names it: {error}"
    );
    assert_eq!(
        std::fs::read_to_string(&category_path).unwrap(),
        damaged_contents
    );
    assert!(book.store.note_ids().unwrap().is_empty());
}

#[test]
fn missing_category_is_still_created() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let mut item = plain_item("Note in fresh.");
    item.categories = vec!["fresh".to_string()];

    let report = commit_text_import(&book, unsorted_request(vec![item])).unwrap();

    assert_eq!(report.created_categories, vec!["fresh".to_string()]);
    assert!(book.store.read_category("fresh").is_ok());
    assert!(report.failure.is_none());
}

#[test]
fn mid_commit_io_failure_reports_exactly_which_items_were_saved() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let request = unsorted_request(vec![
        plain_item("First note."),
        plain_item("   "),
        plain_item("Third note."),
        plain_item("Fourth note."),
    ]);
    let mut save_calls = 0;

    let report = commit_with_note_saver(&book, request, |note| {
        save_calls += 1;
        if save_calls == 2 {
            return Err(CoreError::InvalidBook("disk full".to_string()));
        }
        book.save_note(note)
    })
    .unwrap();

    // The blank item at position 1 is skipped; the save of position 2 fails; 3 is never tried.
    assert_eq!(report.imported_item_positions, vec![0]);
    assert_eq!(report.imported.len(), 1);
    assert_eq!(
        report.first_note_id.as_deref(),
        Some(report.imported[0].as_str())
    );
    let failure = report.failure.expect("failure reported");
    assert_eq!(failure.item_position, 2);
    assert!(failure.message.contains("disk full"));
    let on_disk: Vec<String> = book
        .store
        .note_ids()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(on_disk, report.imported);
}

#[test]
fn successful_commit_lists_every_saved_position_and_no_failure() {
    let dir = tempdir().unwrap();
    let book = new_book(&dir);
    let request = unsorted_request(vec![
        plain_item("One."),
        plain_item(""),
        plain_item("Three."),
    ]);

    let report = commit_text_import(&book, request).unwrap();

    assert_eq!(report.imported_item_positions, vec![0, 2]);
    assert_eq!(report.imported.len(), 2);
    assert!(report.failure.is_none());
}
