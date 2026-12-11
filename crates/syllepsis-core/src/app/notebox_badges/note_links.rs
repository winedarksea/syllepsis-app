//! The notes a body links to: every `syllepsis://note/<id>` markdown link, keyed on the id's ulid
//! tail (as link resolution is), so a link written before the target's rename still counts.

use std::collections::BTreeSet;

use pulldown_cmark::{Event, Options, Parser, Tag};

use crate::publish::links::{parse_note_link, ulid_tail};

/// Lowercase ulids of the notes `body` links to, each once. Links inside code are text, not
/// links, so they are not counted (the parser never reports them as links).
pub(crate) fn linked_note_ulids(body: &str) -> BTreeSet<String> {
    Parser::new_ext(body, Options::all())
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. }) => parse_note_link(&dest_url)
                .map(|(note_ref, _fragment)| ulid_tail(note_ref).to_ascii_lowercase()),
            _ => None,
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
}
