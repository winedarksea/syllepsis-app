use std::collections::HashMap;

use pulldown_cmark::Options;

use super::*;

const KNOWN_ULID: &str = "01jh5k3q2x9y8w7v6t5s4r3q2p";
const MERGED_ULID: &str = "01jh5k3q2x9y8w7v6t5s4r3q2q";
const RESOLVED_ID: &str = "note-trial-fourteen-01jh5k3q2x9y8w7v6t5s4r3q2p";

/// Resolves the known ulid (under any slug) to its note, and the merged ulid to the same note.
fn display_with_known_notes(markdown: &str) -> (String, HashMap<String, usize>) {
    let mut resolve_calls: HashMap<String, usize> = HashMap::new();
    let rewritten = link_note_references_for_display(markdown, Options::all(), &mut |note_ref| {
        *resolve_calls.entry(note_ref.to_string()).or_default() += 1;
        (note_ref.ends_with(KNOWN_ULID) || note_ref.ends_with(MERGED_ULID)).then(|| {
            NoteLinkDisplayTarget {
                note_id: RESOLVED_ID.to_string(),
                label: "Trial *14* [mounting]".to_string(),
            }
        })
    });
    (rewritten, resolve_calls)
}

#[test]
fn resolvable_legacy_mention_becomes_a_titled_link() {
    let (rewritten, _) = display_with_known_notes(&format!("See @note-old-{KNOWN_ULID} today."));
    assert_eq!(
        rewritten,
        format!("See [Trial \\*14\\* \\[mounting\\]](syllepsis://note/{RESOLVED_ID}) today.")
    );
}

#[test]
fn unresolvable_mentions_and_people_stay_as_written() {
    let markdown = "Ask @alice about @note-gone-01jh5k3q2x9y8w7v6t5s4r3q2z.";
    let (rewritten, _) = display_with_known_notes(markdown);
    assert_eq!(rewritten, markdown);
}

#[test]
fn mentions_in_code_and_inside_links_are_untouched() {
    let markdown = format!(
        "`@note-a-{KNOWN_ULID}`\n\n```\n@note-a-{KNOWN_ULID}\n```\n\n\
         [see @note-a-{KNOWN_ULID}](https://example.com)\n"
    );
    let (rewritten, resolve_calls) = display_with_known_notes(&markdown);
    assert_eq!(rewritten, markdown);
    assert!(resolve_calls.is_empty(), "{resolve_calls:?}");
}

#[test]
fn autolink_and_empty_note_link_get_the_title_and_keep_the_heading_slug() {
    let (rewritten, _) = display_with_known_notes(&format!(
        "<syllepsis://note/note-a-{MERGED_ULID}#results> and [](syllepsis://note/note-a-{KNOWN_ULID})"
    ));
    assert_eq!(
        rewritten,
        format!(
            "[Trial \\*14\\* \\[mounting\\]](syllepsis://note/{RESOLVED_ID}#results) and \
             [Trial \\*14\\* \\[mounting\\]](syllepsis://note/{RESOLVED_ID})"
        )
    );
}

#[test]
fn resolvable_note_link_with_text_is_left_exactly_as_written() {
    let markdown = format!("Read [the **trial**](syllepsis://note/note-a-{KNOWN_ULID}#setup).");
    let (rewritten, _) = display_with_known_notes(&markdown);
    assert_eq!(rewritten, markdown);
}

#[test]
fn unresolvable_note_links_show_their_text_only() {
    let missing = "note-gone-01jh5k3q2x9y8w7v6t5s4r3q2z";
    let (rewritten, _) = display_with_known_notes(&format!(
        "Read [the **old** trial](syllepsis://note/{missing}) or <syllepsis://note/{missing}>."
    ));
    // The bare URL is escaped character by character so it renders as literal text.
    assert_eq!(
        rewritten,
        "Read the **old** trial or \
         syllepsis\\:\\/\\/note\\/note\\-gone\\-01jh5k3q2x9y8w7v6t5s4r3q2z."
    );
}

#[test]
fn mention_split_across_emphasis_and_lines_resolves_once_per_reference() {
    let markdown = format!("*@note-a-{KNOWN_ULID}*\nand @note-b-{KNOWN_ULID}\n");
    let (rewritten, resolve_calls) = display_with_known_notes(&markdown);
    assert_eq!(
        rewritten.matches("](syllepsis://note/").count(),
        2,
        "{rewritten}"
    );
    assert_eq!(resolve_calls.len(), 2);
}

#[test]
fn escaped_link_text_stays_literal_whether_or_not_the_link_resolves() {
    let missing_id = "note-gone-01jh5k3q2x9y8w7v6t5s4r3q2z";
    for title in ["` mark", "Use `x` now", "``", "[draft] `", "\\ slash"] {
        let resolving = format!(
            "On {} and `code` after",
            crate::note_links::note_link_markdown(title, RESOLVED_ID, None)
        );
        assert_eq!(display_with_known_notes(&resolving).0, resolving);

        let dead = format!(
            "On {} and `code` after",
            crate::note_links::note_link_markdown(title, missing_id, None)
        );
        let (rewritten, _) = display_with_known_notes(&dead);
        let mut shown_text = String::new();
        let mut code_spans = Vec::new();
        for event in Parser::new_ext(&rewritten, Options::all()) {
            match event {
                Event::Text(text) => shown_text.push_str(&text),
                Event::Code(code) => {
                    shown_text.push_str(&code);
                    code_spans.push(code.to_string());
                }
                _ => {}
            }
        }
        assert_eq!(
            shown_text,
            format!("On {title} and code after"),
            "{rewritten}"
        );
        assert_eq!(code_spans, vec!["code"], "{rewritten}");
    }
}
