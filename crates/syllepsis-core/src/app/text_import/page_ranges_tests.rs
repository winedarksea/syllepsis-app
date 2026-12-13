use super::*;
use crate::app::text_import::{preview_text_import, TextImportOptions, TextImportSplitMode};

/// Join pages the way the PDF plugin does (blank line between pages) and report their spans.
fn paged_source(pages: &[&str]) -> (String, Vec<SourcePageSpan>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    for (position, page) in pages.iter().enumerate() {
        if position > 0 {
            text.push_str("\n\n");
        }
        let start = text.len();
        text.push_str(page);
        spans.push(SourcePageSpan {
            page_number: position as u32 + 1,
            start,
            end: text.len(),
        });
    }
    (text, spans)
}

fn options(split_mode: TextImportSplitMode) -> TextImportOptions {
    TextImportOptions {
        split_mode,
        ..TextImportOptions::default()
    }
}

fn page_ranges_of(preview: &TextImportPreview) -> Vec<(Option<u32>, Option<u32>)> {
    preview
        .items
        .iter()
        .map(|item| (item.page_start, item.page_end))
        .collect()
}

#[test]
fn paragraph_items_get_the_page_they_came_from() {
    let (text, spans) = paged_source(&[
        "Intro paragraph.\n\nSecond paragraph on page one.",
        "Results on page two.",
        "Discussion on page three.",
    ]);
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::Paragraph));
    assign_page_ranges(&mut preview, &text, &spans);
    assert_eq!(
        page_ranges_of(&preview),
        vec![
            (Some(1), Some(1)),
            (Some(1), Some(1)),
            (Some(2), Some(2)),
            (Some(3), Some(3)),
        ]
    );
}

#[test]
fn a_one_note_import_spans_every_page() {
    let (text, spans) = paged_source(&["First page.", "Middle page.", "Last page."]);
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::OneNote));
    assign_page_ranges(&mut preview, &text, &spans);
    assert_eq!(page_ranges_of(&preview), vec![(Some(1), Some(3))]);
}

#[test]
fn a_line_repeated_on_every_page_maps_to_the_occurrence_in_order() {
    // Running headers repeat on each page; each item must take the next occurrence, not the first.
    let (text, spans) = paged_source(&["Chapter 3", "Chapter 3", "Chapter 3"]);
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::Paragraph));
    assign_page_ranges(&mut preview, &text, &spans);
    assert_eq!(
        page_ranges_of(&preview),
        vec![(Some(1), Some(1)), (Some(2), Some(2)), (Some(3), Some(3))]
    );
}

#[test]
fn list_items_with_rewritten_markers_still_locate() {
    let (text, spans) = paged_source(&["* alpha point\n* beta point", "1. gamma point"]);
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::Smart));
    assign_page_ranges(&mut preview, &text, &spans);
    assert_eq!(
        page_ranges_of(&preview),
        vec![(Some(1), Some(1)), (Some(1), Some(1)), (Some(2), Some(2))]
    );
}

#[test]
fn outline_promotions_locate_inside_their_parent_range() {
    let first_page = "Overview\n\tFirst point\n\tMethods\n\t\tSimple setup\n\t\tCover options\n\t\t\tdetail a\n\t\t\tdetail b\n\t\t\tdetail c\n\t\t\tdetail d\n\t\t\tdetail e";
    let (text, spans) = paged_source(&[first_page, "Appendix\n\tappendix one\n\tappendix two"]);
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::Outline));
    assign_page_ranges(&mut preview, &text, &spans);
    let promoted = preview
        .items
        .iter()
        .find(|item| item.parent_index.is_some())
        .expect("the large subtree is promoted");
    assert!(promoted.title.contains("Cover options"));
    assert_eq!((promoted.page_start, promoted.page_end), (Some(1), Some(1)));
    let appendix_note = preview
        .items
        .iter()
        .find(|item| item.title.contains("appendix two"))
        .unwrap();
    assert_eq!(appendix_note.page_start, Some(2));
    assert!(preview.items.iter().all(|item| item.page_start.is_some()));
}

#[test]
fn an_outline_child_whose_parent_cannot_be_located_keeps_no_pages() {
    // Page 1 repeats the child's heading (a contents page); searching from 0 would wrongly
    // claim page 1 for a child whose text is on page 2.
    let contents_page = "Contents\n\tCover options";
    let body_page = "Overview\n\tFirst point\n\tMethods\n\t\tSimple setup\n\t\tCover options\n\t\t\tdetail a\n\t\t\tdetail b\n\t\t\tdetail c\n\t\t\tdetail d\n\t\t\tdetail e";
    let (text, spans) = paged_source(&[contents_page, body_page]);
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::Outline));
    let promoted_position = preview
        .items
        .iter()
        .position(|item| item.parent_index.is_some())
        .expect("the large subtree is promoted");
    let parent_index = preview.items[promoted_position].parent_index.unwrap();
    let parent = preview
        .items
        .iter_mut()
        .find(|item| item.index == parent_index)
        .unwrap();
    parent.body = "Rewritten by the user and no longer in the source".to_string();
    assign_page_ranges(&mut preview, &text, &spans);
    let promoted = &preview.items[promoted_position];
    assert!(promoted.title.contains("Cover options"));
    assert_eq!((promoted.page_start, promoted.page_end), (None, None));
}

#[test]
fn invalid_spans_leave_items_without_pages_and_warn() {
    let (text, _) = paged_source(&["Only page."]);
    let out_of_bounds = [SourcePageSpan {
        page_number: 1,
        start: 0,
        end: text.len() + 10,
    }];
    let mut preview = preview_text_import(&text, &options(TextImportSplitMode::Paragraph));
    assign_page_ranges(&mut preview, &text, &out_of_bounds);
    assert_eq!(page_ranges_of(&preview), vec![(None, None)]);
    assert!(preview
        .warnings
        .contains(&INVALID_PAGE_SPANS_WARNING.to_string()));
}

#[test]
fn no_spans_is_a_no_op() {
    let mut preview = preview_text_import("Plain text.", &options(TextImportSplitMode::Paragraph));
    assign_page_ranges(&mut preview, "Plain text.", &[]);
    assert_eq!(page_ranges_of(&preview), vec![(None, None)]);
    assert!(preview.warnings.is_empty());
}
