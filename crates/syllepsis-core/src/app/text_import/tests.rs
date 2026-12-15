//! Preview splitting and commit chaining tests for the text importer.

use super::*;
use crate::id::NoteId;
use crate::model::PriorRef;
use crate::storage::{Book, NoteStore};
use chrono::{TimeZone, Utc};
use tempfile::tempdir;

fn defaults(mode: TextImportSplitMode) -> TextImportOptions {
    TextImportOptions {
        split_mode: mode,
        ..TextImportOptions::default()
    }
}

#[test]
fn previews_one_note_import() {
    let preview = preview_text_import(
        "Title\n\nBody paragraph.",
        &defaults(TextImportSplitMode::OneNote),
    );
    assert_eq!(preview.items.len(), 1);
    assert_eq!(preview.items[0].title, "Title");
    assert!(preview.items[0].body.contains("Body paragraph."));
}

#[test]
fn splits_non_empty_lines() {
    let preview = preview_text_import("a\n\nb\nc", &defaults(TextImportSplitMode::NonEmptyLine));
    assert_eq!(preview.items.len(), 3);
    assert_eq!(preview.items[1].body, "b");
}

#[test]
fn paragraph_split_keeps_code_fence_intact() {
    let input = "First.\n\n```rust\nfn main() {}\n```\n\nLast.";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Paragraph));
    assert_eq!(preview.items.len(), 3);
    assert_eq!(preview.items[1].block_kind, TextImportBlockKind::Code);
    assert!(preview.items[1].body.contains("fn main"));
}

#[test]
fn paragraph_split_respects_long_outer_code_fence() {
    let input = "Before.\n\n````\n# Notes\n\n```python\nprint('nested')\n```\n````\n\nAfter.";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Paragraph));
    assert_eq!(preview.items.len(), 3);
    assert_eq!(preview.items[1].block_kind, TextImportBlockKind::Code);
    assert!(preview.items[1].body.contains("```python"));
    assert!(preview.items[1].body.contains("````"));
    assert_eq!(preview.items[2].body, "After.");
}

#[test]
fn paragraph_split_does_not_close_tilde_fence_on_backticks() {
    let input = "~~~~\n```python\nprint('nested')\n```\n~~~~\n\nAfter.";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Paragraph));
    assert_eq!(preview.items.len(), 2);
    assert_eq!(preview.items[0].block_kind, TextImportBlockKind::Code);
    assert!(preview.items[0].body.contains("```python"));
    assert_eq!(preview.items[1].body, "After.");
}

#[test]
fn smart_split_detects_headings_tables_and_lists() {
    let input = "# Chapter\n\nIntro.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n- one\n- two";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Smart));
    assert_eq!(preview.categories[0].name, "chapter");
    assert_eq!(
        preview.items[0].category_context.as_deref(),
        Some("chapter")
    );
    assert_eq!(preview.items[1].block_kind, TextImportBlockKind::Table);
    assert_eq!(preview.items[2].block_kind, TextImportBlockKind::List);
    assert_eq!(
        preview.items[2].intended_prior.as_ref().unwrap().kind,
        PriorKind::BulletPoint
    );
}

#[test]
fn converts_indented_outline_lines_to_bullets() {
    let mut options = defaults(TextImportSplitMode::Smart);
    options.convert_indented_lists = true;
    let preview = preview_text_import("Parent\n  child\n  second", &options);
    assert!(preview
        .items
        .iter()
        .any(|item| item.body.contains("- child")));
}

#[test]
fn outline_commit_starts_a_chain_per_section() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let input =
        "Section one\n\tfirst note\n\tsecond note\nSection two\n\tthird note\n\tfourth note\n";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Outline));
    assert_eq!(preview.items.len(), 4);
    let report = commit_text_import(
        &book,
        TextImportCommitRequest {
            items: preview.items,
            categories: preview.categories,
            placement: TextImportPlacement::Unsorted,
            frontmatter: None,
            origin: None,
            keep_as_reference: false,
        },
    )
    .unwrap();
    assert_eq!(report.imported.len(), 4);
    let note = |i: usize| {
        book.store
            .read_note(&NoteId::parse(&report.imported[i]).unwrap())
            .unwrap()
    };
    // Each section head starts its own category chain; followers chain to the previous note.
    assert!(matches!(
        note(0).prior.as_ref().unwrap().target,
        PriorRef::Category(ref name) if name == "section-one"
    ));
    assert!(matches!(
        note(1).prior.as_ref().unwrap().target,
        PriorRef::Note(ref id) if id == &note(0).id
    ));
    assert!(matches!(
        note(2).prior.as_ref().unwrap().target,
        PriorRef::Category(ref name) if name == "section-two"
    ));
    assert!(matches!(
        note(3).prior.as_ref().unwrap().target,
        PriorRef::Note(ref id) if id == &note(2).id
    ));
}

#[test]
fn commit_merges_extra_item_categories() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let preview = preview_text_import("One note body.", &defaults(TextImportSplitMode::OneNote));
    let mut items = preview.items;
    items[0].categories = vec!["concrete".to_string(), "insulation".to_string()];
    let report = commit_text_import(
        &book,
        TextImportCommitRequest {
            items,
            categories: preview.categories,
            placement: TextImportPlacement::Unsorted,
            frontmatter: None,
            origin: None,
            keep_as_reference: false,
        },
    )
    .unwrap();
    let note = book
        .store
        .read_note(&NoteId::parse(&report.imported[0]).unwrap())
        .unwrap();
    assert!(note.categories.contains(&"concrete".to_string()));
    assert!(note.categories.contains(&"insulation".to_string()));
    assert!(report.created_categories.contains(&"concrete".to_string()));
    assert!(report
        .created_categories
        .contains(&"insulation".to_string()));
}

#[test]
fn commit_applies_frontmatter_tags_and_dates_to_every_note() {
    use crate::model::NoteStatus;
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let input = "---\ncreated: 2023-05-01T10:00:00Z\nupdated: 2023-06-02\ntags:\n  - project/alpha\n  - idea\naliases:\n  - Alt Name\nstatus: in-progress\n---\nFirst note.\n\nSecond note.";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Paragraph));
    // The fence never becomes a note, and the preview carries the mapped frontmatter.
    assert!(preview.items.iter().all(|item| !item.body.contains("---")));
    let fm = preview.frontmatter.clone().unwrap();
    assert_eq!(fm.status, Some(NoteStatus::Active));
    let report = commit_text_import(
        &book,
        TextImportCommitRequest {
            items: preview.items,
            categories: preview.categories,
            placement: TextImportPlacement::Unsorted,
            frontmatter: preview.frontmatter,
            origin: None,
            keep_as_reference: false,
        },
    )
    .unwrap();
    assert_eq!(report.imported.len(), 2);
    for (position, id) in report.imported.iter().enumerate() {
        let note = book.store.read_note(&NoteId::parse(id).unwrap()).unwrap();
        assert_eq!(
            note.metadata.dates.created,
            Utc.with_ymd_and_hms(2023, 5, 1, 10, 0, 0).unwrap()
        );
        assert_eq!(
            note.metadata.dates.updated,
            Utc.with_ymd_and_hms(2023, 6, 2, 0, 0, 0).unwrap()
        );
        assert!(note.categories.contains(&"project-alpha".to_string()));
        assert!(note.categories.contains(&"idea".to_string()));
        // Status and aliases are file-level, so only the first note carries them.
        if position == 0 {
            assert_eq!(note.metadata.status, Some(NoteStatus::Active));
            assert_eq!(note.summary, "Also known as: Alt Name");
        } else {
            assert_eq!(note.metadata.status, None);
            assert!(note.summary.is_empty());
        }
    }
    assert!(report
        .created_categories
        .contains(&"project-alpha".to_string()));
    assert!(report.created_categories.contains(&"idea".to_string()));
}

#[test]
fn commit_request_without_frontmatter_field_deserializes() {
    let json = serde_json::json!({
        "items": [],
        "categories": [],
        "placement": { "kind": "unsorted" }
    });
    let request: TextImportCommitRequest = serde_json::from_value(json).unwrap();
    assert!(request.frontmatter.is_none());
}

#[test]
fn commit_chains_imported_notes_in_order() {
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let preview = preview_text_import(
        "# Section\n\nOne.\n\nTwo.",
        &defaults(TextImportSplitMode::Smart),
    );
    let report = commit_text_import(
        &book,
        TextImportCommitRequest {
            items: preview.items,
            categories: preview.categories,
            placement: TextImportPlacement::Unsorted,
            frontmatter: None,
            origin: None,
            keep_as_reference: false,
        },
    )
    .unwrap();
    assert_eq!(report.imported.len(), 2);
    assert_eq!(report.created_categories, vec!["section".to_string()]);
    let first = book
        .store
        .read_note(&NoteId::parse(&report.imported[0]).unwrap())
        .unwrap();
    let second = book
        .store
        .read_note(&NoteId::parse(&report.imported[1]).unwrap())
        .unwrap();
    assert!(matches!(
        first.prior.as_ref().unwrap().target,
        PriorRef::Category(ref name) if name == "section"
    ));
    assert!(matches!(
        second.prior.as_ref().unwrap().target,
        PriorRef::Note(ref id) if id == &first.id
    ));
}

#[test]
fn heading_keeps_hashes_that_are_not_a_closing_sequence() {
    // "C#" has no space before its trailing hash, so CommonMark keeps it as title text.
    assert_eq!(
        parse_heading("# Learning C#"),
        Some((1, "Learning C#".to_string()))
    );
    assert_eq!(parse_heading("## F# ##"), Some((2, "F#".to_string())));
    assert_eq!(
        parse_heading("### Title ###  "),
        Some((3, "Title".to_string()))
    );
    assert_eq!(parse_heading("# Tab\t##"), Some((1, "Tab".to_string())));
}

#[test]
fn heading_of_only_hashes_is_empty_not_a_stray_hash() {
    assert_eq!(parse_heading("# #"), Some((1, String::new())));
    assert_eq!(parse_heading("## ###"), Some((2, String::new())));
}

#[test]
fn commit_applies_status_and_aliases_only_to_first_note() {
    use crate::model::NoteStatus;
    let dir = tempdir().unwrap();
    let book = Book::create(dir.path().join("book"), "Book").unwrap();
    let input = "---\ncreated: 2023-05-01\ntags:\n  - idea\naliases:\n  - Alt Name\nstatus: done\n---\nFirst note.\n\nSecond note.";
    let preview = preview_text_import(input, &defaults(TextImportSplitMode::Paragraph));
    let report = commit_text_import(
        &book,
        TextImportCommitRequest {
            items: preview.items,
            categories: preview.categories,
            placement: TextImportPlacement::Unsorted,
            frontmatter: preview.frontmatter,
            origin: None,
            keep_as_reference: false,
        },
    )
    .unwrap();
    assert_eq!(report.imported.len(), 2);
    let first = book
        .store
        .read_note(&NoteId::parse(&report.imported[0]).unwrap())
        .unwrap();
    let second = book
        .store
        .read_note(&NoteId::parse(&report.imported[1]).unwrap())
        .unwrap();
    assert_eq!(first.metadata.status, Some(NoteStatus::Done));
    assert_eq!(first.summary, "Also known as: Alt Name");
    // Fragments keep the shared tags and dates but not the file-level status or aliases.
    assert_eq!(second.metadata.status, None);
    assert!(second.summary.is_empty());
    assert!(second.categories.contains(&"idea".to_string()));
    assert_eq!(
        second.metadata.dates.created,
        Utc.with_ymd_and_hms(2023, 5, 1, 0, 0, 0).unwrap()
    );
}
