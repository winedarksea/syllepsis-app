//! A text-import commit files every note under one import batch, and stamps the source (with
//! each note's own page range) only when the user imports as a source.

use super::*;
use crate::id::NoteId;
use crate::model::{Note, SOURCE_KIND_PDF};
use crate::storage::{Book, NoteStore};
use tempfile::tempdir;

fn paged_item(body: &str, page_start: u32, page_end: u32) -> TextImportPreviewItem {
    let mut preview = preview_text_import(body, &TextImportOptions::default());
    let mut item = preview.items.remove(0);
    item.page_start = Some(page_start);
    item.page_end = Some(page_end);
    item
}

fn request(
    items: Vec<TextImportPreviewItem>,
    origin: Option<TextImportOriginRequest>,
) -> TextImportCommitRequest {
    TextImportCommitRequest {
        items,
        categories: Vec::new(),
        placement: TextImportPlacement::Unsorted,
        frontmatter: None,
        origin,
        keep_as_reference: false,
    }
}

fn pdf_source_origin() -> TextImportOriginRequest {
    TextImportOriginRequest {
        import_batch_label: Some("chen-2024.pdf".into()),
        import_as_source: true,
        source: Some(TextImportSourceDetails {
            source_id: None,
            title: "Chen et al.".into(),
            kind: SOURCE_KIND_PDF.into(),
            original_filename: Some("chen-2024.pdf".into()),
        }),
        ..Default::default()
    }
}

fn saved_notes(book: &Book, report: &TextImportReport) -> Vec<Note> {
    report
        .imported
        .iter()
        .map(|id| book.store.read_note(&NoteId::parse(id).unwrap()).unwrap())
        .collect()
}

#[test]
fn every_imported_note_shares_one_batch_and_own_notes_have_no_source() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let preview = preview_text_import("First.\n\nSecond.", &TextImportOptions::default());
    let report = commit_text_import(&book, request(preview.items, None)).unwrap();
    assert_eq!(report.source_id, None);
    let notes = saved_notes(&book, &report);
    assert_eq!(notes.len(), 2);
    for note in &notes {
        let batch = note.metadata.origin.import_batch.as_ref().unwrap();
        assert_eq!(batch.id, report.import_batch_id);
        assert!(batch.imported_at.is_some());
        assert!(note.metadata.origin.source.is_none());
    }
}

#[test]
fn import_as_source_stamps_the_source_with_each_notes_page_range() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let items = vec![
        paged_item("Abstract text.", 1, 1),
        paged_item("Method text.", 2, 4),
    ];
    let report = commit_text_import(&book, request(items, Some(pdf_source_origin()))).unwrap();
    let source_id = report.source_id.clone().expect("a source id is minted");
    let notes = saved_notes(&book, &report);
    let pages: Vec<(Option<u32>, Option<u32>)> = notes
        .iter()
        .map(|note| {
            let source = note.metadata.origin.source.as_ref().unwrap();
            assert_eq!(source.source_id, source_id);
            assert_eq!(source.title, "Chen et al.");
            assert_eq!(source.kind, SOURCE_KIND_PDF);
            assert_eq!(source.original_filename.as_deref(), Some("chen-2024.pdf"));
            (source.page_start, source.page_end)
        })
        .collect();
    assert_eq!(pages, vec![(Some(1), Some(1)), (Some(2), Some(4))]);
    let batch = notes[0].metadata.origin.import_batch.as_ref().unwrap();
    assert_eq!(batch.label, "chen-2024.pdf");
}

#[test]
fn a_retry_with_the_reported_batch_and_source_ids_joins_the_same_import() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let first = commit_text_import(
        &book,
        request(
            vec![paged_item("Saved first.", 1, 1)],
            Some(pdf_source_origin()),
        ),
    )
    .unwrap();
    let mut retry_origin = pdf_source_origin();
    retry_origin.import_batch_id = Some(first.import_batch_id.clone());
    retry_origin.source.as_mut().unwrap().source_id = first.source_id.clone();
    let retry = commit_text_import(
        &book,
        request(
            vec![paged_item("Saved on retry.", 2, 2)],
            Some(retry_origin),
        ),
    )
    .unwrap();
    assert_eq!(retry.import_batch_id, first.import_batch_id);
    assert_eq!(retry.source_id, first.source_id);
    let retried_note = &saved_notes(&book, &retry)[0];
    assert_eq!(
        retried_note
            .metadata
            .origin
            .import_batch
            .as_ref()
            .unwrap()
            .id,
        first.import_batch_id
    );
}

#[test]
fn an_invalid_origin_request_rejects_the_commit_before_any_write() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let missing_details = TextImportOriginRequest {
        import_as_source: true,
        ..Default::default()
    };
    let forged_batch_id = TextImportOriginRequest {
        import_batch_id: Some("../../not-an-id".into()),
        ..Default::default()
    };
    let mut untitled_source = pdf_source_origin();
    untitled_source.source.as_mut().unwrap().title = "  ".into();
    for origin in [missing_details, forged_batch_id, untitled_source] {
        let items = vec![paged_item("Never written.", 1, 1)];
        assert!(commit_text_import(&book, request(items, Some(origin))).is_err());
    }
    assert!(book.store.note_ids().unwrap().is_empty());
}

#[test]
fn sources_kept_as_reference_leave_the_placement_queue_in_the_same_write() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let mut sectioned = paged_item("Method text.", 2, 4);
    sectioned.category_context = Some("methods".into());
    let items = vec![paged_item("Abstract text.", 1, 1), sectioned];
    let mut kept = request(items, Some(pdf_source_origin()));
    kept.keep_as_reference = true;

    let report = commit_text_import(&book, kept).unwrap();

    let notes = saved_notes(&book, &report);
    assert_eq!(notes.len(), 2);
    for note in &notes {
        assert!(note.metadata.lifecycle.reference_only);
        assert_eq!(note.prior, None);
        assert!(note.metadata.origin.source.is_some());
    }
    assert_eq!(notes[1].categories, vec!["methods".to_string()]);
    assert!(crate::app::commands::unsorted_notes(&book)
        .unwrap()
        .is_empty());
}

#[test]
fn keeping_as_reference_and_placing_in_the_book_is_refused_before_any_write() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let mut contradictory = request(vec![paged_item("Text.", 1, 1)], None);
    contradictory.keep_as_reference = true;
    contradictory.placement = TextImportPlacement::Category {
        category: "chapter".into(),
    };
    assert!(commit_text_import(&book, contradictory).is_err());
    assert!(book.store.read_all_notes().unwrap().is_empty());
    assert!(book.store.categories().unwrap().is_empty());
}
