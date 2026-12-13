//! The heading slug rule: how a heading's text becomes the `#<slug>` of a note link, and the id
//! a published heading carries.
//!
//! Rule (mirrored by `headingSlug` / `uniqueHeadingSlugs` in `frontend/src/lib/noteLinks.ts`):
//! 1. The base slug is [`crate::id::slugify`] of the heading's text content (markup removed):
//!    common accented Latin letters fold to ASCII, any other non-ASCII character and every
//!    non-alphanumeric run separates words, words are lowercased, the stopwords `a an and are as
//!    at be but by for if in into is it of on or the to with` are dropped (unless that drops every
//!    word), and words are joined with `-` while the result stays within 32 characters (a first
//!    word longer than that is cut to 32).
//! 2. An empty base slug (a heading with no letters or digits) becomes [`EMPTY_HEADING_SLUG`].
//! 3. Within one note (one published page), the n-th heading (n >= 2) with the same base slug
//!    gets `<base>-<n>`, counting in document order.
//!
//! One rule for note links and published heading ids, so a `#slug` written in the app also lands
//! on the right heading of a per-note published page.

use std::collections::HashMap;

/// The slug of a heading whose text yields no slug words (e.g. `## ???`).
pub const EMPTY_HEADING_SLUG: &str = "section";

/// Steps 1 and 2 of the rule: the base slug of one heading's text.
pub fn heading_slug(heading_text: &str) -> String {
    let base = crate::id::slugify(heading_text);
    if base.is_empty() {
        EMPTY_HEADING_SLUG.to_string()
    } else {
        base
    }
}

/// Step 3 of the rule: assigns each heading of one note (or page), in document order, its unique
/// slug.
#[derive(Debug, Default)]
pub struct HeadingSlugAllocator {
    occurrences_by_base_slug: HashMap<String, u32>,
}

impl HeadingSlugAllocator {
    pub fn new() -> HeadingSlugAllocator {
        HeadingSlugAllocator::default()
    }

    /// The slug for the next heading, whose text is `heading_text`.
    pub fn assign(&mut self, heading_text: &str) -> String {
        let base = heading_slug(heading_text);
        let occurrence = self
            .occurrences_by_base_slug
            .entry(base.clone())
            .or_insert(0);
        *occurrence += 1;
        if *occurrence == 1 {
            base
        } else {
            format!("{base}-{occurrence}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_slug_allocator_dedupes_with_numeric_suffix() {
        let mut allocator = HeadingSlugAllocator::new();
        assert_eq!(allocator.assign("Overview"), "overview");
        assert_eq!(allocator.assign("Overview"), "overview-2");
        assert_eq!(allocator.assign("Overview"), "overview-3");
        assert_eq!(allocator.assign("!!!"), "section");
        assert_eq!(allocator.assign("!!!"), "section-2");
    }
}
