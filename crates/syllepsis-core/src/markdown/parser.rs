//! Thin wrapper over `pulldown-cmark`. Kept behind this seam so the parser can be swapped
//! without touching callers (AGENTS.md: clean library boundaries).
//!
//! Two jobs in Phase 1:
//! - [`section_anchors`] enumerates a body's visible headings (none inside a `%%comment%%`) so
//!   links of the form `syllepsis://note/<id>#<heading-slug>` can resolve to a position inside a
//!   note. Slugs follow the one note-link rule ([`HeadingSlugAllocator`]) over those visible
//!   headings, so a slug made here matches the one the reader, search passages and the publisher
//!   compute for the same heading.
//! - [`to_html`] renders a body to HTML (comments stripped first) for previews and the
//!   future read-only server view.

use crate::markdown::dialect;
use crate::markdown::dialect::comment_byte_ranges;
use crate::note_links::HeadingSlugAllocator;
use pulldown_cmark::{html, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A markdown heading within a note body — a link target for intra-note section links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionAnchor {
    /// Heading depth 1–6.
    pub level: u8,
    /// The heading's text content.
    pub text: String,
    /// The heading's `#<heading-slug>` fragment: unique within the body, by the note-link rule.
    pub slug: String,
}

/// A heading with where it sits in the body: lets a match or a cursor find its nearest section
/// (search passages) and lets a split land exactly before a heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingSpan {
    pub anchor: SectionAnchor,
    /// Byte offset in the body where the heading's markdown starts (its `#` or setext text).
    pub byte_start: usize,
    /// Byte offset just past the heading's markdown (a setext underline included).
    pub byte_end: usize,
}

/// Enumerate the headings a reader sees in a body (none inside a `%%comment%%`), in document
/// order, with slugs allocated over those headings only.
pub fn section_anchors(body: &str) -> Vec<SectionAnchor> {
    visible_heading_spans(body)
        .into_iter()
        .map(|span| span.anchor)
        .collect()
}

/// Headings of the raw `body` (offsets index the raw body, as stored passage ranges do), minus
/// any inside a `%%comment%%`, which the reader never sees. Slugs are allocated again over the
/// kept headings: a hidden repeat must not shift the `-n` suffix of a visible one.
pub fn visible_heading_spans(body: &str) -> Vec<HeadingSpan> {
    let comments = comment_byte_ranges(body);
    let mut headings = heading_spans(body);
    headings.retain(|heading| {
        !comments
            .iter()
            .any(|comment| comment.start < heading.byte_end && heading.byte_start < comment.end)
    });
    let mut slug_allocator = HeadingSlugAllocator::new();
    for heading in &mut headings {
        heading.anchor.slug = slug_allocator.assign(&heading.anchor.text);
    }
    headings
}

/// The headings of `body` with their byte ranges in `body`, in document order. Slugs are
/// allocated over every heading of `body`: callers that drop some headings (hidden in comments)
/// must allocate again over what they keep.
pub fn heading_spans(body: &str) -> Vec<HeadingSpan> {
    let mut spans = Vec::new();
    let mut slug_allocator = HeadingSlugAllocator::new();
    let mut current: Option<(u8, String, usize)> = None;

    for (event, range) in Parser::new_ext(body, Options::empty()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                current = Some((heading_level_to_u8(level), String::new(), range.start));
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, ref mut buffer, _)) = current {
                    buffer.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((level, text, byte_start)) = current.take() {
                    let slug = slug_allocator.assign(&text);
                    spans.push(HeadingSpan {
                        anchor: SectionAnchor { level, text, slug },
                        byte_start,
                        byte_end: range.end,
                    });
                }
            }
            _ => {}
        }
    }
    spans
}

/// Render a body to HTML, stripping `%%comments%%` first. Standard CommonMark plus tables and
/// strikethrough; the Syllepsis-specific inline tokens (cloze, loc) are rendered by the
/// frontend editor, not here.
pub fn to_html(body: &str) -> String {
    let cleaned = dialect::strip_comments(body);
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let parser = Parser::new_ext(&cleaned, options);
    let mut html_out = String::new();
    html::push_html(&mut html_out, parser);
    html_out
}

fn heading_level_to_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerates_section_anchors() {
        let body = "# Overview\n\nText.\n\n## Energy Loads\n\nMore.";
        let anchors = section_anchors(body);
        assert_eq!(anchors.len(), 2);
        assert_eq!(anchors[0].level, 1);
        assert_eq!(anchors[0].slug, "overview");
        assert_eq!(anchors[1].level, 2);
        assert_eq!(anchors[1].slug, "energy-loads");
    }

    #[test]
    fn section_anchor_slugs_follow_the_note_link_rule_with_repeat_suffixes() {
        let body = "# Trial\n\n## Trial\n\n## Notes on the Trial\n\n## ???\n\n## Trial";
        let slugs: Vec<String> = section_anchors(body)
            .into_iter()
            .map(|anchor| anchor.slug)
            .collect();
        assert_eq!(
            slugs,
            ["trial", "trial-2", "notes-trial", "section", "trial-3"]
        );
    }

    #[test]
    fn heading_spans_point_at_each_heading_in_the_body() {
        let body = "Intro.\n\n# Trial 14\n\nText.\n\nSetext *title*\n---\n\nMore.";
        let spans = heading_spans(body);
        assert_eq!(spans.len(), 2);
        assert_eq!(
            &body[spans[0].byte_start..spans[0].byte_end].trim_end(),
            &"# Trial 14"
        );
        assert_eq!(spans[0].anchor.slug, "trial-14");
        assert_eq!(spans[1].anchor.text, "Setext title");
        assert_eq!(
            &body[spans[1].byte_start..spans[1].byte_end].trim_end(),
            &"Setext *title*\n---"
        );
    }

    #[test]
    fn section_anchors_skip_commented_headings_and_number_visible_repeats() {
        let body = "%%\n## Trial\n%%\n\n## Trial\n\nText.\n\n## Trial\n";
        let slugs: Vec<String> = section_anchors(body)
            .into_iter()
            .map(|anchor| anchor.slug)
            .collect();
        assert_eq!(slugs, vec!["trial", "trial-2"]);
    }

    #[test]
    fn renders_html_without_comments() {
        let html = to_html("Hello %%internal note%% **world**");
        assert!(html.contains("<strong>world</strong>"));
        assert!(!html.contains("internal note"));
    }
}
