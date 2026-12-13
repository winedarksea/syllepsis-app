//! Assembling per-page extraction results into the import text. Kept free of Extism and lopdf so
//! the "no page silently vanishes" rule is unit-testable on the native target.

use serde::Serialize;

/// Text inserted in place of a page whose extraction failed, so the user sees exactly which page
/// is missing from the import instead of the document silently shrinking.
pub fn failed_page_placeholder(page_number: u32) -> String {
    format!("[page {page_number}: text could not be extracted]")
}

/// Text inserted in place of a page that extracted to nothing (a scanned or image-only page), so
/// a partly scanned document does not import as a shorter text with no hint that pages are missing.
pub fn empty_page_placeholder(page_number: u32) -> String {
    format!("[page {page_number}: no extractable text]")
}

/// Separator between pages in the import text: a blank line, so a page break also ends a paragraph.
const PAGE_SEPARATOR: &str = "\n\n";

/// Where one page's text sits in [`AssembledPages::text`]: bytes `[start, end)`. Field names match
/// the host's `SourcePageSpan`, which reads them from the plugin output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PageSpan {
    pub page_number: u32,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledPages {
    pub text: String,
    pub pages: Vec<PageSpan>,
}

/// Join pages (already in reading order) with blank lines and record each page's span, so the
/// host can tell which pages every imported note came from. Every page leaves a trace: failed
/// pages and pages with no extractable text become a placeholder naming the page.
pub fn assemble_page_texts<E>(
    pages: impl IntoIterator<Item = (u32, Result<String, E>)>,
) -> AssembledPages {
    let mut assembled = AssembledPages {
        text: String::new(),
        pages: Vec::new(),
    };
    for (page_number, extraction) in pages {
        let page_text = match extraction {
            Ok(extracted) if extracted.trim().is_empty() => empty_page_placeholder(page_number),
            Ok(extracted) => extracted.trim().to_string(),
            Err(_) => failed_page_placeholder(page_number),
        };
        if !assembled.pages.is_empty() {
            assembled.text.push_str(PAGE_SEPARATOR);
        }
        let start = assembled.text.len();
        assembled.text.push_str(&page_text);
        assembled.pages.push(PageSpan {
            page_number,
            start,
            end: assembled.text.len(),
        });
    }
    assembled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_page_is_replaced_by_a_visible_placeholder_in_order() {
        let pages: Vec<(u32, Result<String, ()>)> = vec![
            (1, Ok("First page.".to_string())),
            (2, Err(())),
            (3, Ok("  Third page.  ".to_string())),
        ];
        assert_eq!(
            assemble_page_texts(pages).text,
            "First page.\n\n[page 2: text could not be extracted]\n\nThird page."
        );
    }

    #[test]
    fn pages_with_no_extractable_text_get_a_visible_placeholder() {
        // lopdf returns Ok("") for scanned or image-only pages, not Err.
        let pages: Vec<(u32, Result<String, ()>)> = vec![
            (1, Ok("   ".to_string())),
            (2, Ok("Body".to_string())),
            (3, Ok(String::new())),
        ];
        assert_eq!(
            assemble_page_texts(pages).text,
            "[page 1: no extractable text]\n\nBody\n\n[page 3: no extractable text]"
        );
    }

    #[test]
    fn page_spans_cover_each_page_text_exactly() {
        let pages: Vec<(u32, Result<String, ()>)> = vec![
            (1, Ok(" Alpha ".to_string())),
            (2, Err(())),
            (5, Ok("Omega".to_string())),
        ];
        let assembled = assemble_page_texts(pages);
        let page_texts: Vec<(u32, &str)> = assembled
            .pages
            .iter()
            .map(|span| (span.page_number, &assembled.text[span.start..span.end]))
            .collect();
        assert_eq!(
            page_texts,
            vec![
                (1, "Alpha"),
                (2, "[page 2: text could not be extracted]"),
                (5, "Omega"),
            ]
        );
    }
}
