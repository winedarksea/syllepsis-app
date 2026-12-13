//! Page ranges for preview items split from a paged source (a PDF).
//!
//! The splitters work on plain text and do not track offsets, so pages are recovered afterwards:
//! each item's first and last lines are located in the source text and mapped through the page
//! spans the import plugin reported. Items are disjoint and in source order, except outline
//! promotions, whose text sits inside their parent's range; the search floor follows that shape
//! so a short repeated line is matched at the occurrence that belongs to the item.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::outline::SPLIT_NOTE_MARKER;
use super::TextImportPreview;

/// The byte range `[start, end)` of `text` that came from page `page_number` (1-based), as an
/// import plugin reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcePageSpan {
    pub page_number: u32,
    pub start: usize,
    pub end: usize,
}

/// Preview warning when a plugin's spans do not describe its own text. The import still works,
/// only without page numbers.
pub const INVALID_PAGE_SPANS_WARNING: &str =
    "Page numbers are unavailable: the import plugin reported page positions that do not match its text.";

/// Set `page_start`/`page_end` on every item whose text can be located in `source_text`. Items
/// that cannot be located (rewritten by the user or an AI split) keep `None` rather than a guess.
/// Invalid spans (a plugin is untrusted) leave every item without pages and add a warning.
pub fn assign_page_ranges(
    preview: &mut TextImportPreview,
    source_text: &str,
    spans: &[SourcePageSpan],
) {
    if spans.is_empty() {
        return;
    }
    if !spans_are_valid(source_text, spans) {
        preview
            .warnings
            .push(INVALID_PAGE_SPANS_WARNING.to_string());
        return;
    }
    let mut located_by_index: HashMap<usize, (usize, usize)> = HashMap::new();
    let mut end_of_previous_top_level_item = 0usize;
    let mut end_of_previous_child_by_parent: HashMap<usize, usize> = HashMap::new();
    for item in &mut preview.items {
        let search_floor = match item.parent_index {
            None => end_of_previous_top_level_item,
            Some(parent_index) => {
                // An outline child's text lies inside its parent's range. Without that anchor a
                // search from 0 could match an earlier occurrence (a contents page, a running
                // header) and record a wrong page, so the child keeps `None` instead.
                let Some((parent_start, _)) = located_by_index.get(&parent_index).copied() else {
                    continue;
                };
                let previous_sibling_end = end_of_previous_child_by_parent
                    .get(&parent_index)
                    .copied()
                    .unwrap_or(0);
                parent_start.max(previous_sibling_end)
            }
        };
        let Some((start, end)) = locate_body(source_text, &item.body, search_floor) else {
            continue;
        };
        located_by_index.insert(item.index, (start, end));
        match item.parent_index {
            None => end_of_previous_top_level_item = end,
            Some(parent_index) => {
                end_of_previous_child_by_parent.insert(parent_index, end);
            }
        }
        item.page_start = page_containing(spans, start);
        // `end` is exclusive; the last byte of the match decides the closing page.
        item.page_end = page_containing(spans, end.saturating_sub(1)).or(item.page_start);
    }
}

fn spans_are_valid(text: &str, spans: &[SourcePageSpan]) -> bool {
    let mut previous_end = 0usize;
    spans.iter().all(|span| {
        let ordered = span.start >= previous_end && span.start <= span.end;
        previous_end = span.end;
        ordered && span.page_number > 0 && text.get(span.start..span.end).is_some()
    })
}

/// Byte range in `source_text` from the start of the body's first line to the end of its last,
/// both searched at or after `search_floor`.
fn locate_body(source_text: &str, body: &str, search_floor: usize) -> Option<(usize, usize)> {
    let mut probes = body.lines().filter_map(source_probe);
    let first_probe = probes.next()?;
    let start = find_from(source_text, first_probe, search_floor)?;
    let first_end = start + first_probe.len();
    let end = probes
        .next_back()
        .and_then(|last_probe| {
            find_from(source_text, last_probe, first_end).map(|found| found + last_probe.len())
        })
        .unwrap_or(first_end);
    Some((start, end))
}

/// The part of a body line that appears verbatim in the source: splitters re-indent lines,
/// rewrite list markers and append the outline split marker, but never change the words.
fn source_probe(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let without_split_marker = trimmed.strip_suffix(SPLIT_NOTE_MARKER).unwrap_or(trimmed);
    let without_list_marker = strip_list_marker(without_split_marker).trim();
    (!without_list_marker.is_empty()).then_some(without_list_marker)
}

fn strip_list_marker(line: &str) -> &str {
    if let Some(rest) = line
        .strip_prefix(['-', '*', '+'])
        .filter(|rest| rest.starts_with(char::is_whitespace))
    {
        return rest;
    }
    let digit_count = line.chars().take_while(char::is_ascii_digit).count();
    if digit_count > 0 {
        if let Some(rest) = line[digit_count..]
            .strip_prefix(['.', ')'])
            .filter(|rest| rest.starts_with(char::is_whitespace))
        {
            return rest;
        }
    }
    line
}

fn find_from(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .find(needle)
        .map(|offset| from + offset)
}

fn page_containing(spans: &[SourcePageSpan], offset: usize) -> Option<u32> {
    spans
        .iter()
        .find(|span| span.start <= offset && offset < span.end)
        .map(|span| span.page_number)
}

#[cfg(test)]
#[path = "page_ranges_tests.rs"]
mod tests;
