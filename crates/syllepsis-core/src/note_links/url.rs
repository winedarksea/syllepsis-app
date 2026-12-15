//! The `syllepsis://note/<id>[#<heading-slug>]` URL and the markdown link that carries it.
//!
//! Contract (mirrored by `buildNoteLinkUrl` / `parseNoteLinkUrl` / `noteLinkMarkdown` in
//! `frontend/src/lib/noteLinks.ts`):
//! - the URL is [`NOTE_LINK_URL_PREFIX`] + the note id, then `#` + the heading slug when one is
//!   given (an empty slug is the same as none);
//! - parsing splits on the first `#`; a URL with an empty id is not a note link;
//! - the markdown link text has `\`, `[`, `]` and the backtick backslash-escaped and its whitespace
//!   runs flattened to single spaces, so a title can neither end the link early, break the line,
//!   nor open a code span that swallows the link;
//! - a destination containing whitespace, `(`, `)`, `<` or `>` is wrapped in `<...>` (with `<`
//!   and `>` escaped), the CommonMark form that keeps such an id in one destination.

/// Scheme and host every note link starts with.
pub const NOTE_LINK_URL_PREFIX: &str = "syllepsis://note/";

/// A parsed note link: the id as written (its slug may be stale) and the heading slug, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedNoteLink<'a> {
    pub note_ref: &'a str,
    pub heading_slug: Option<&'a str>,
}

/// `syllepsis://note/<note_id>`, plus `#<heading_slug>` when a non-empty slug is given.
pub fn build_note_link_url(note_id: &str, heading_slug: Option<&str>) -> String {
    match heading_slug.filter(|slug| !slug.is_empty()) {
        Some(slug) => format!("{NOTE_LINK_URL_PREFIX}{note_id}#{slug}"),
        None => format!("{NOTE_LINK_URL_PREFIX}{note_id}"),
    }
}

/// Split a link destination into note id and heading slug. `None` for any URL that is not a note
/// link, including `syllepsis://note/` with no id.
pub fn parse_note_link_url(destination: &str) -> Option<ParsedNoteLink<'_>> {
    let rest = destination.strip_prefix(NOTE_LINK_URL_PREFIX)?;
    let (note_ref, heading_slug) = match rest.split_once('#') {
        Some((note_ref, fragment)) => (note_ref, Some(fragment)),
        None => (rest, None),
    };
    (!note_ref.is_empty()).then_some(ParsedNoteLink {
        note_ref,
        heading_slug,
    })
}

/// A note URL written as plain text (not as a markdown link): its byte range in that text, the
/// `#fragment` included, and the id it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BareNoteLinkUrl<'a> {
    pub range: std::ops::Range<usize>,
    pub note_ref: &'a str,
}

/// Every [`NOTE_LINK_URL_PREFIX`] URL in plain `text`. In running text the id ends at the first
/// character an id never holds (punctuation, whitespace), and a `#fragment` runs to whitespace.
/// The id may be empty (`syllepsis://note/` alone): callers that scrub decide what that means.
pub fn bare_note_link_urls_in_text(text: &str) -> Vec<BareNoteLinkUrl<'_>> {
    let mut found = Vec::new();
    let mut search_from = 0;
    while let Some(relative_start) = text[search_from..].find(NOTE_LINK_URL_PREFIX) {
        let start = search_from + relative_start;
        let id_start = start + NOTE_LINK_URL_PREFIX.len();
        let after_prefix = &text[id_start..];
        let id_length = after_prefix
            .find(|character: char| !is_bare_note_id_character(character))
            .unwrap_or(after_prefix.len());
        let mut end = id_start + id_length;
        if let Some(fragment) = text[end..].strip_prefix('#') {
            end += 1 + fragment.find(char::is_whitespace).unwrap_or(fragment.len());
        }
        found.push(BareNoteLinkUrl {
            range: start..end,
            note_ref: &text[id_start..id_start + id_length],
        });
        search_from = end;
    }
    found
}

fn is_bare_note_id_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '-' || character == '_'
}

/// The ulid tail of a note-id-shaped string: link resolution keys on this, never the slug.
pub fn ulid_tail(note_ref: &str) -> &str {
    note_ref.rsplit('-').next().unwrap_or(note_ref)
}

/// `[<link_text>](syllepsis://note/<note_id>[#<heading_slug>])`, with the text escaped by
/// [`escape_note_link_text`]. Callers choose the text (title, or their own untitled label).
pub fn note_link_markdown(link_text: &str, note_id: &str, heading_slug: Option<&str>) -> String {
    let url = build_note_link_url(note_id, heading_slug);
    format!(
        "[{}]({})",
        escape_note_link_text(link_text),
        markdown_link_destination(&url)
    )
}

/// Link text safe inside `[...]`: whitespace runs (line breaks included) become one space, and
/// `\`, `[`, `]` and the backtick are backslash-escaped. A bare backtick pairs with a later one on
/// the line into a code span, which CommonMark reads before links, so the link would be lost.
pub fn escape_note_link_text(link_text: &str) -> String {
    let flattened = link_text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut escaped = String::with_capacity(flattened.len());
    for character in flattened.chars() {
        if matches!(character, '[' | ']' | '\\' | '`') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// The destination as written between `(` and `)`. Ids may legally hold spaces or parentheses
/// (hand-written ids), which would end a bare destination early.
pub(super) fn markdown_link_destination(url: &str) -> String {
    let needs_angle_brackets = url
        .chars()
        .any(|character| character.is_whitespace() || "()<>".contains(character));
    if !needs_angle_brackets {
        return url.to_string();
    }
    let mut wrapped = String::with_capacity(url.len() + 2);
    wrapped.push('<');
    for character in url.chars() {
        if matches!(character, '<' | '>' | '\\') {
            wrapped.push('\\');
        }
        wrapped.push(character);
    }
    wrapped.push('>');
    wrapped
}

#[cfg(test)]
mod tests {
    use super::*;
    use pulldown_cmark::{Event, Parser, Tag};

    #[test]
    fn note_link_markdown_round_trips_through_the_markdown_parser() {
        for note_id in [
            "note-hello-01jh5k3q2x9y8w7v6t5s4r3q2p",
            "note-hand written (draft)-01jh5k3q2x9y8w7v6t5s4r3q2p",
        ] {
            let markdown = note_link_markdown("A [bracketed]\ntitle", note_id, Some("results"));
            let parsed_destinations: Vec<String> = Parser::new(&markdown)
                .filter_map(|event| match event {
                    Event::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
                    _ => None,
                })
                .collect();
            assert_eq!(parsed_destinations.len(), 1, "{markdown}");
            let parsed = parse_note_link_url(&parsed_destinations[0]).unwrap();
            assert_eq!(parsed.note_ref, note_id);
            assert_eq!(parsed.heading_slug, Some("results"));
            let link_text: String = Parser::new(&markdown)
                .filter_map(|event| match event {
                    Event::Text(text) => Some(text.to_string()),
                    _ => None,
                })
                .collect();
            assert_eq!(link_text, "A [bracketed] title");
        }
    }

    #[test]
    fn parse_rejects_other_urls_and_an_empty_id() {
        assert_eq!(parse_note_link_url("https://example.com"), None);
        assert_eq!(parse_note_link_url("syllepsis://note/"), None);
        assert_eq!(parse_note_link_url("syllepsis://note/#intro"), None);
    }

    #[test]
    fn bare_urls_in_text_take_the_id_and_fragment() {
        let text = "a syllepsis://note/note-x-01jh5k3q2x9y8w7v6t5s4r3q2p#my-part, b \
                    syllepsis://note/abc. syllepsis://note/";
        let found = bare_note_link_urls_in_text(text);
        let found_texts: Vec<(&str, &str)> = found
            .iter()
            .map(|url| (&text[url.range.clone()], url.note_ref))
            .collect();
        assert_eq!(
            found_texts,
            vec![
                (
                    "syllepsis://note/note-x-01jh5k3q2x9y8w7v6t5s4r3q2p#my-part,",
                    "note-x-01jh5k3q2x9y8w7v6t5s4r3q2p"
                ),
                ("syllepsis://note/abc", "abc"),
                ("syllepsis://note/", ""),
            ]
        );
    }
}
