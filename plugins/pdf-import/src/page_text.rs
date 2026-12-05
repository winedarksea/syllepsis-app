//! Assembling per-page extraction results into the import text. Kept free of Extism and lopdf so
//! the "no page silently vanishes" rule is unit-testable on the native target.

/// Text inserted in place of a page whose extraction failed, so the user sees exactly which page
/// is missing from the import instead of the document silently shrinking.
pub fn failed_page_placeholder(page_number: u32) -> String {
    format!("[page {page_number}: text could not be extracted]")
}

/// Join pages (already in reading order) with blank lines. Failed pages become a placeholder;
/// pages that extracted to empty text (blank pages) are skipped, since there is nothing to lose.
pub fn assemble_page_texts<E>(pages: impl IntoIterator<Item = (u32, Result<String, E>)>) -> String {
    let mut text = String::new();
    for (page_number, extraction) in pages {
        let page_text = match extraction {
            Ok(extracted) => extracted.trim().to_string(),
            Err(_) => failed_page_placeholder(page_number),
        };
        if !page_text.is_empty() {
            text.push_str(&page_text);
            text.push_str("\n\n");
        }
    }
    text.trim_end().to_string()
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
    fn blank_pages_are_skipped() {
        let pages: Vec<(u32, Result<String, ()>)> =
            vec![(1, Ok("   ".to_string())), (2, Ok("Body".to_string()))];
        assert_eq!(assemble_page_texts(pages), "Body");
    }
}
