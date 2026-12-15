//! Note references prepared for Read and Book View: a markdown-to-markdown pass run just before
//! rendering, so the reader sees titles instead of ids.
//!
//! - A legacy `@<id>` mention whose note resolves becomes `[<title>](syllepsis://note/<id>)`.
//! - A `<syllepsis://note/<id>>` autolink, or a note link with empty text, gets the title as text.
//! - A note link or mention that does not resolve shows as plain text (the link's own text, or the
//!   mention as written), never as a link that leads nowhere.
//! - Everything else is left byte-for-byte as written; code is never touched.
//!
//! Display only: the rewritten markdown is never saved.

use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

use super::outgoing::legacy_mentions_in_text;
use super::url::{build_note_link_url, markdown_link_destination, parse_note_link_url};

/// Where a resolvable note reference should lead and what to call it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteLinkDisplayTarget {
    /// The id to open (a merged note's reference resolves to the note it was merged into).
    pub note_id: String,
    /// The visible link text: the note's title or its untitled stand-in.
    pub label: String,
}

/// One replacement of a source byte range.
struct SourceEdit {
    range: Range<usize>,
    replacement: String,
}

/// A note link that is open while its children stream past.
struct OpenNoteLink {
    whole_link_range: Range<usize>,
    link_type: LinkType,
    destination: String,
    heading_slug: Option<String>,
    target: Option<NoteLinkDisplayTarget>,
    children_range: Option<Range<usize>>,
}

/// A run of adjacent prose text events: pulldown may split one sentence into several.
struct ProseRun {
    range: Range<usize>,
    text: String,
}

/// Rewrite `markdown` for display as described in the module docs. `resolve` answers for one
/// note reference as written (`<id>` of a link, or the id a mention names); it is called once per
/// reference, so callers that hit storage should memoise.
pub fn link_note_references_for_display(
    markdown: &str,
    options: Options,
    resolve: &mut dyn FnMut(&str) -> Option<NoteLinkDisplayTarget>,
) -> String {
    let mut edits: Vec<SourceEdit> = Vec::new();
    let mut open_note_links: Vec<OpenNoteLink> = Vec::new();
    // Any link (note or not), image, code block or metadata block we are inside: mentions there
    // stay text (no links inside links, no rewriting code).
    let mut non_prose_depth = 0usize;
    let mut prose_run: Option<ProseRun> = None;

    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        if let Some(open_link) = open_note_links.last_mut() {
            if !matches!(event, Event::End(TagEnd::Link)) {
                let children = open_link.children_range.get_or_insert(range.clone());
                children.start = children.start.min(range.start);
                children.end = children.end.max(range.end);
            }
        }
        match event {
            Event::Text(text) if non_prose_depth == 0 => {
                match prose_run.as_mut() {
                    Some(run) if run.range.end == range.start => {
                        run.range.end = range.end;
                        run.text.push_str(&text);
                    }
                    _ => {
                        flush_prose_run(markdown, prose_run.take(), resolve, &mut edits);
                        prose_run = Some(ProseRun {
                            range: range.clone(),
                            text: text.to_string(),
                        });
                    }
                }
                continue;
            }
            Event::Start(Tag::Link {
                link_type,
                ref dest_url,
                ..
            }) => {
                non_prose_depth += 1;
                if let Some(parsed) = parse_note_link_url(dest_url) {
                    open_note_links.push(OpenNoteLink {
                        whole_link_range: range.clone(),
                        link_type,
                        destination: dest_url.to_string(),
                        heading_slug: parsed.heading_slug.map(str::to_string),
                        target: resolve(parsed.note_ref),
                        children_range: None,
                    });
                }
            }
            Event::End(TagEnd::Link) => {
                non_prose_depth = non_prose_depth.saturating_sub(1);
                if open_note_links
                    .last()
                    .is_some_and(|open| open.whole_link_range.end == range.end)
                {
                    let closed = open_note_links.pop().expect("checked above");
                    edits.extend(edit_for_closed_note_link(markdown, closed));
                }
            }
            Event::Start(Tag::Image { .. } | Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => {
                non_prose_depth += 1
            }
            Event::End(TagEnd::Image | TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => {
                non_prose_depth = non_prose_depth.saturating_sub(1)
            }
            _ => {}
        }
        flush_prose_run(markdown, prose_run.take(), resolve, &mut edits);
    }
    flush_prose_run(markdown, prose_run.take(), resolve, &mut edits);
    apply_source_edits(markdown, edits)
}

/// Turn the resolvable mentions of one prose run into links. A run whose source differs from its
/// text (escapes, entities) is left alone, since its text offsets do not map onto the source.
fn flush_prose_run(
    markdown: &str,
    run: Option<ProseRun>,
    resolve: &mut dyn FnMut(&str) -> Option<NoteLinkDisplayTarget>,
    edits: &mut Vec<SourceEdit>,
) {
    let Some(run) = run else { return };
    if markdown.get(run.range.clone()) != Some(run.text.as_str()) {
        return;
    }
    for mention in legacy_mentions_in_text(&run.text) {
        if let Some(target) = resolve(&mention.note_ref) {
            edits.push(SourceEdit {
                range: run.range.start + mention.span.start..run.range.start + mention.span.end,
                replacement: display_link_markdown(&target, None),
            });
        }
    }
}

fn edit_for_closed_note_link(markdown: &str, closed: OpenNoteLink) -> Option<SourceEdit> {
    let inner_source = closed
        .children_range
        .clone()
        .map(|children| with_leading_escape(markdown, children))
        .and_then(|children| markdown.get(children))
        .unwrap_or("");
    let replacement = match (&closed.target, closed.link_type) {
        (Some(target), LinkType::Autolink) => {
            display_link_markdown(target, closed.heading_slug.as_deref())
        }
        (Some(target), _) if inner_source.trim().is_empty() => {
            display_link_markdown(target, closed.heading_slug.as_deref())
        }
        (Some(_), _) => return None,
        (None, LinkType::Autolink) => escape_markdown_literal(&closed.destination),
        (None, _) => inner_source.to_string(),
    };
    Some(SourceEdit {
        range: closed.whole_link_range,
        replacement,
    })
}

/// The parser's range for an escaped character starts after its backslash. Dropping the backslash
/// would turn literal text (a title's backtick or bracket) back into markup once the link is gone.
fn with_leading_escape(markdown: &str, children: Range<usize>) -> Range<usize> {
    let starts_escaped = markdown[..children.start].ends_with('\\');
    children.start - usize::from(starts_escaped)..children.end
}

/// The link shown for a resolved reference. The label is escaped as literal text: a title is
/// shown as written, never read as markdown or HTML.
fn display_link_markdown(target: &NoteLinkDisplayTarget, heading_slug: Option<&str>) -> String {
    format!(
        "[{}]({})",
        escape_markdown_literal(&target.label),
        markdown_link_destination(&build_note_link_url(&target.note_id, heading_slug))
    )
}

/// `text` as literal markdown: whitespace runs flattened to one space and every ASCII punctuation
/// character backslash-escaped (CommonMark allows escaping any of them).
fn escape_markdown_literal(text: &str) -> String {
    let flattened = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut escaped = String::with_capacity(flattened.len());
    for character in flattened.chars() {
        if character.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Apply non-overlapping edits (collected in document order) to `markdown`.
fn apply_source_edits(markdown: &str, mut edits: Vec<SourceEdit>) -> String {
    if edits.is_empty() {
        return markdown.to_string();
    }
    edits.sort_by_key(|edit| edit.range.start);
    let mut rewritten = String::with_capacity(markdown.len());
    let mut copied_up_to = 0;
    for edit in edits {
        if edit.range.start < copied_up_to {
            // Overlap cannot happen (mentions are skipped inside links), but if it ever did,
            // keeping the source text is the safe choice.
            continue;
        }
        rewritten.push_str(&markdown[copied_up_to..edit.range.start]);
        rewritten.push_str(&edit.replacement);
        copied_up_to = edit.range.end;
    }
    rewritten.push_str(&markdown[copied_up_to..]);
    rewritten
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
