//! Assembling per-page extraction results into the import text. Kept free of Extism and lopdf so
//! the "no page silently vanishes" rule is unit-testable on the native target.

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

/// Join pages (already in reading order) with blank lines. Every page leaves a trace: failed pages
/// and pages with no extractable text become a placeholder naming the page.
pub fn assemble_page_texts<E>(pages: impl IntoIterator<Item = (u32, Result<String, E>)>) -> String {
    let page_texts: Vec<String> = pages
        .into_iter()
        .map(|(page_number, extraction)| match extraction {
            Ok(extracted) if extracted.trim().is_empty() => empty_page_placeholder(page_number),
            Ok(extracted) => extracted.trim().to_string(),
            Err(_) => failed_page_placeholder(page_number),
        })
        .collect();
    page_texts.join("\n\n")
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
            assemble_page_texts(pages),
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
            assemble_page_texts(pages),
            "[page 1: no extractable text]\n\nBody\n\n[page 3: no extractable text]"
        );
    }
}
