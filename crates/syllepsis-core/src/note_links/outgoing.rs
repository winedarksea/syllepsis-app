//! The notes a body links to: every `syllepsis://note/<id>` markdown link and every legacy
//! `@<id>` mention, keyed on the id's ulid tail (as resolution is), so a link written before the
//! target's rename still counts.
//!
//! Text inside code (spans and blocks) is code, not links, so it never counts: the markdown
//! parser never reports it as a link or as prose text.

use std::collections::BTreeSet;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeStream};

use super::reference::note_reference_ulid;
use super::url::parse_note_link_url;
use crate::markdown::dialect::REFERENCE_RE;

/// A legacy mention found in prose: its byte span (the `@` through the token's end) within the
/// text it was found in, and the reference as written (resolve it with
/// [`super::reference::note_reference_lookup_id`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyMention {
    pub span: std::ops::Range<usize>,
    pub note_ref: String,
}

/// The legacy `@<id>` mentions in one run of prose text, in order. The token shape is the
/// dialect's `@reference` ([`REFERENCE_RE`]: after whitespace or at the start, so `me@host` is not
/// one); only tokens that name a note ([`note_reference_ulid`]) count, so `@alice` is a person.
pub fn legacy_mentions_in_text(prose_text: &str) -> Vec<LegacyMention> {
    REFERENCE_RE
        .captures_iter(prose_text)
        .filter_map(|captures| {
            let token = captures.get(1)?;
            note_reference_ulid(token.as_str())?;
            // The `@` sits right before the token; the optional leading whitespace is not part of
            // the mention.
            Some(LegacyMention {
                span: token.start() - 1..token.end(),
                note_ref: token.as_str().to_string(),
            })
        })
        .collect()
}

/// Every note reference in `body` (link destinations and legacy mentions), as written.
///
/// Mentions count only where the Read view would turn them into links: never in code or metadata
/// blocks, and never inside any link's text or an image's alt text (a link cannot hold a link).
/// Inline code arrives as `Code`, never `Text`, so it never matches.
fn body_note_references(body: &str) -> Vec<String> {
    let mut references = Vec::new();
    let mut non_prose_depth = 0usize;
    for event in TextMergeStream::new(Parser::new_ext(body, Options::all())) {
        match event {
            Event::Start(Tag::Link { dest_url, .. }) => {
                non_prose_depth += 1;
                if let Some(parsed) = parse_note_link_url(&dest_url) {
                    references.push(parsed.note_ref.to_string());
                }
            }
            Event::Start(Tag::Image { .. } | Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => {
                non_prose_depth += 1
            }
            Event::End(
                TagEnd::Link | TagEnd::Image | TagEnd::CodeBlock | TagEnd::MetadataBlock(_),
            ) => non_prose_depth = non_prose_depth.saturating_sub(1),
            Event::Text(text) if non_prose_depth == 0 => {
                references.extend(
                    legacy_mentions_in_text(&text)
                        .into_iter()
                        .map(|mention| mention.note_ref),
                );
            }
            _ => {}
        }
    }
    references
}

/// Lowercase ulids of the notes `body` links to (links and legacy mentions), each once.
pub fn linked_note_ulids(body: &str) -> BTreeSet<String> {
    body_note_references(body)
        .iter()
        .filter_map(|note_ref| note_reference_ulid(note_ref))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_note_link_ulids_once_and_ignores_code_and_other_urls() {
        let body = "See [a](syllepsis://note/note-old-slug-01JH5K3Q2X9Y8W7V6T5S4R3Q2P#part) and \
                    [again](syllepsis://note/note-new-01jh5k3q2x9y8w7v6t5s4r3q2p), \
                    <syllepsis://note/note-b-01jh5k3q2x9y8w7v6t5s4r3q2q>, \
                    [web](https://example.com).\n\n\
                    `[code](syllepsis://note/note-c-01jh5k3q2x9y8w7v6t5s4r3q2r)`\n";
        let linked: Vec<String> = linked_note_ulids(body).into_iter().collect();
        assert_eq!(
            linked,
            vec![
                "01jh5k3q2x9y8w7v6t5s4r3q2p".to_string(),
                "01jh5k3q2x9y8w7v6t5s4r3q2q".to_string()
            ]
        );
    }

    #[test]
    fn a_written_link_counts_when_its_title_and_the_text_after_it_hold_backticks() {
        for (title, text_after) in [
            ("The ` mark", "and `code` after"),
            ("Use `x` now", "and ` after"),
            ("``", "and `` after"),
        ] {
            let link = crate::note_links::note_link_markdown(
                title,
                "note-a-01jh5k3q2x9y8w7v6t5s4r3q2p",
                None,
            );
            let linked: Vec<String> = linked_note_ulids(&format!("On {link} {text_after}"))
                .into_iter()
                .collect();
            assert_eq!(linked, vec!["01jh5k3q2x9y8w7v6t5s4r3q2p"], "{title}");
        }
    }

    #[test]
    fn legacy_mentions_count_as_links_outside_code_only() {
        let body =
            "Met @note-trial-14-01jh5k3q2x9y8w7v6t5s4r3q2s and @01jh5k3q2x9y8w7v6t5s4r3q2t.\n\
                    Mail me@note-x-01jh5k3q2x9y8w7v6t5s4r3q2v, ask @alice.\n\n\
                    `@note-code-01jh5k3q2x9y8w7v6t5s4r3q2w`\n\n\
                    ```\n@note-fence-01jh5k3q2x9y8w7v6t5s4r3q2x\n```\n";
        let linked: Vec<String> = linked_note_ulids(body).into_iter().collect();
        assert_eq!(
            linked,
            vec![
                "01jh5k3q2x9y8w7v6t5s4r3q2s".to_string(),
                "01jh5k3q2x9y8w7v6t5s4r3q2t".to_string()
            ]
        );
    }

    #[test]
    fn uppercase_and_bare_ulid_links_count_under_the_lowercase_ulid() {
        let body = "[a](syllepsis://note/note-x-01JH5K3Q2X9Y8W7V6T5S4R3Q2P) \
                    [b](syllepsis://note/01jh5k3q2x9y8w7v6t5s4r3q2q) \
                    [c](syllepsis://note/not-a-note) @01JH5K3Q2X9Y8W7V6T5S4R3Q2R";
        let linked: Vec<String> = linked_note_ulids(body).into_iter().collect();
        assert_eq!(
            linked,
            vec![
                "01jh5k3q2x9y8w7v6t5s4r3q2p".to_string(),
                "01jh5k3q2x9y8w7v6t5s4r3q2q".to_string(),
                "01jh5k3q2x9y8w7v6t5s4r3q2r".to_string()
            ]
        );
    }

    #[test]
    fn mentions_inside_any_link_text_or_image_alt_do_not_count() {
        // The Read view leaves these as text (a link cannot hold a link), so they are not links.
        let body = "[see @note-a-01jh5k3q2x9y8w7v6t5s4r3q2s](https://example.com) \
                    ![@note-b-01jh5k3q2x9y8w7v6t5s4r3q2t](pic.png) \
                    [other @note-c-01jh5k3q2x9y8w7v6t5s4r3q2v](syllepsis://note/note-d-01jh5k3q2x9y8w7v6t5s4r3q2w)";
        let linked: Vec<String> = linked_note_ulids(body).into_iter().collect();
        assert_eq!(linked, vec!["01jh5k3q2x9y8w7v6t5s4r3q2w".to_string()]);
    }

    #[test]
    fn legacy_mention_span_starts_at_the_at_sign() {
        let text = "see @note-a-01jh5k3q2x9y8w7v6t5s4r3q2p.";
        let mentions = legacy_mentions_in_text(text);
        assert_eq!(mentions.len(), 1);
        assert_eq!(
            &text[mentions[0].span.clone()],
            "@note-a-01jh5k3q2x9y8w7v6t5s4r3q2p"
        );
    }
}
