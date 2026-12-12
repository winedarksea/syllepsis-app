//! The notes a body links to: every `syllepsis://note/<id>` markdown link and every legacy
//! `@<id>` mention, keyed on the id's ulid tail (as resolution is), so a link written before the
//! target's rename still counts.
//!
//! Text inside code (spans and blocks) is code, not links, so it never counts: the markdown
//! parser never reports it as a link or as prose text.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeStream};
use regex::Regex;

use super::url::{parse_note_link_url, ulid_tail};
use crate::id::{is_valid_ulid, NoteId};

/// `@` then a note-id-shaped token, at the start of a text run or after whitespace (so an email
/// address `me@host` is not a mention). The same token shape as the dialect's `@reference`.
static LEGACY_MENTION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)@([A-Za-z0-9][\w-]*)").unwrap());

/// Type prefix given to a mention written as a bare ulid (`@01jh...`), which has none. Lookups
/// key on the ulid, so the prefix only has to make the id parse.
const BARE_ULID_MENTION_TYPE_PREFIX: &str = "note";

/// A legacy mention found in prose: its byte span (the `@` through the token's end) within the
/// text it was found in, and the id it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyMention {
    pub span: std::ops::Range<usize>,
    pub note_id: NoteId,
}

/// The legacy `@<id>` mentions in one run of prose text, in order. Only tokens that are a valid
/// note id (`type-slug-ulid`) or a bare ulid count; `@alice` is a person, not a note.
pub fn legacy_mentions_in_text(prose_text: &str) -> Vec<LegacyMention> {
    LEGACY_MENTION_RE
        .captures_iter(prose_text)
        .filter_map(|captures| {
            let token = captures.get(1)?;
            let note_id = note_id_for_reference_token(token.as_str())?;
            // The `@` sits right before the token; the optional leading whitespace is not part of
            // the mention.
            Some(LegacyMention {
                span: token.start() - 1..token.end(),
                note_id,
            })
        })
        .collect()
}

/// The note id a written reference names: a full id, or a bare ulid (given a placeholder type
/// prefix). `None` when the token names no note.
pub(crate) fn note_id_for_reference_token(token: &str) -> Option<NoteId> {
    if let Ok(note_id) = NoteId::parse(token) {
        return Some(note_id);
    }
    let lowercase_token = token.to_ascii_lowercase();
    is_valid_ulid(&lowercase_token)
        .then(|| NoteId::with_ulid(BARE_ULID_MENTION_TYPE_PREFIX, "", &lowercase_token))
}

/// What one body references, in document order: note-link destinations and legacy mentions.
enum BodyNoteReference {
    Link(String),
    LegacyMention(NoteId),
}

/// Every note reference in `body`. Code block contents arrive as `Text` events too, so they are
/// skipped explicitly; inline code arrives as `Code` and never matches.
fn body_note_references(body: &str) -> Vec<BodyNoteReference> {
    let mut references = Vec::new();
    let mut code_or_metadata_block_depth = 0usize;
    for event in TextMergeStream::new(Parser::new_ext(body, Options::all())) {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => {
                code_or_metadata_block_depth += 1
            }
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => {
                code_or_metadata_block_depth = code_or_metadata_block_depth.saturating_sub(1)
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                if let Some(parsed) = parse_note_link_url(&dest_url) {
                    references.push(BodyNoteReference::Link(parsed.note_ref.to_string()));
                }
            }
            Event::Text(text) if code_or_metadata_block_depth == 0 => {
                references.extend(
                    legacy_mentions_in_text(&text)
                        .into_iter()
                        .map(|mention| BodyNoteReference::LegacyMention(mention.note_id)),
                );
            }
            _ => {}
        }
    }
    references
}

/// The ids of every legacy `@<id>` mention in `body`'s prose (not in code), each once, in first
/// seen order.
pub fn legacy_mention_note_ids(body: &str) -> Vec<NoteId> {
    let mut seen_ulids = BTreeSet::new();
    body_note_references(body)
        .into_iter()
        .filter_map(|reference| match reference {
            BodyNoteReference::LegacyMention(note_id) => Some(note_id),
            BodyNoteReference::Link(_) => None,
        })
        .filter(|note_id| seen_ulids.insert(note_id.ulid().to_string()))
        .collect()
}

/// Lowercase ulids of the notes `body` links to (links and legacy mentions), each once.
pub fn linked_note_ulids(body: &str) -> BTreeSet<String> {
    body_note_references(body)
        .into_iter()
        .map(|reference| match reference {
            BodyNoteReference::Link(note_ref) => ulid_tail(&note_ref).to_ascii_lowercase(),
            BodyNoteReference::LegacyMention(note_id) => note_id.ulid().to_ascii_lowercase(),
        })
        .filter(|linked_ulid| !linked_ulid.is_empty())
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
        let mentioned: Vec<String> = legacy_mention_note_ids(body)
            .into_iter()
            .map(|note_id| note_id.as_str().to_string())
            .collect();
        assert_eq!(
            mentioned,
            vec![
                "note-trial-14-01jh5k3q2x9y8w7v6t5s4r3q2s".to_string(),
                "note-01jh5k3q2x9y8w7v6t5s4r3q2t".to_string()
            ]
        );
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
