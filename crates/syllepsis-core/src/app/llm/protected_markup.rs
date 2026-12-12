//! Whether a Grammar or Rewrite reply kept the note's protected markup: the tokens the app reads
//! back out of a body (`#tags`, `@refs`, `loc:`), the `||cloze||` spans study mode depends on, and
//! code. The prompts ask for these to be copied exactly; a reply that changes them still becomes a
//! proposal, but with a review warning so it is never applied automatically.

use crate::markdown::dialect::{
    cloze_spans, code_region_texts, extract_categories, extract_locations, extract_references,
};

/// `original_body` is the comment-stripped body the model saw; `reply_body` is the reply before
/// hidden comments are re-attached. Tags, refs and locations compare as sets (adding one counts
/// as a change); each cloze span and code region must appear verbatim in the reply.
pub fn protected_markup_changed(original_body: &str, reply_body: &str) -> bool {
    let same_set = |extract: fn(&str) -> Vec<String>| {
        let mut original = extract(original_body);
        let mut reply = extract(reply_body);
        original.sort();
        reply.sort();
        original == reply
    };
    let verbatim_kept = |spans: Vec<&str>| spans.iter().all(|span| reply_body.contains(span));
    !(same_set(extract_categories)
        && same_set(extract_references)
        && same_set(extract_locations)
        && verbatim_kept(cloze_spans(original_body))
        && verbatim_kept(code_region_texts(original_body)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = "Pack for ||c1::Paris|city|| #travel with @sam at loc:48.8,2.3.\n\n\
                        Run `weather paris` first.\n\n```sh\necho hi\n```\n";

    #[test]
    fn a_reply_that_only_edits_prose_keeps_the_markup() {
        let reply = "Pack carefully for ||c1::Paris|city|| #travel with @sam at loc:48.8,2.3.\n\n\
                     Run `weather paris` beforehand.\n\n```sh\necho hi\n```";
        assert!(!protected_markup_changed(BODY, reply));
        assert!(!protected_markup_changed("plain prose", "Plain prose."));
    }

    #[test]
    fn dropping_or_altering_any_protected_item_is_a_change() {
        for changed in [
            BODY.replace("||c1::Paris|city||", "Paris"),
            BODY.replace("#travel", "travel"),
            BODY.replace("@sam", "Sam"),
            BODY.replace("loc:48.8,2.3", "the station"),
            BODY.replace("`weather paris`", "`weather Paris`"),
            BODY.replace("echo hi", "echo hello"),
            format!("{BODY} #extra"),
        ] {
            assert!(protected_markup_changed(BODY, &changed), "{changed}");
        }
    }
}
