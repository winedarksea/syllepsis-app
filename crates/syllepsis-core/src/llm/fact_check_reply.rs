//! Parses a fact-check reply (`assessment: <LABEL>` then `notes: <explanation>`) line by line.
//! It looks like YAML but is not parsed as YAML: as a plain scalar, an explanation with a colon
//! failed the parse, a `#tag` started a comment and cut it short, and a later "Key: value" line
//! was swallowed as an unknown key. Here everything after `notes:` is the explanation, verbatim.

use crate::llm::reply_fences::unwrap_whole_reply_fence;
use crate::model::FactCheckAssessment;

const ASSESSMENT_KEY: &str = "assessment:";
const NOTES_KEY: &str = "notes:";

/// The assessment label and explanation of a fact-check reply. No recognised label gives
/// [`FactCheckAssessment::ResponseFailed`] with the raw reply, so the user still sees it.
pub fn parse_fact_check_response(text: &str) -> (FactCheckAssessment, String) {
    let reply = unwrap_whole_reply_fence(text);
    let lines: Vec<&str> = reply.lines().collect();
    let Some(assessment_index) = lines
        .iter()
        .position(|line| value_after_key(line, ASSESSMENT_KEY).is_some())
    else {
        return (FactCheckAssessment::ResponseFailed, text.to_string());
    };
    let label = value_after_key(lines[assessment_index], ASSESSMENT_KEY).unwrap_or_default();
    let assessment = assessment_from_label(label);
    if assessment == FactCheckAssessment::ResponseFailed {
        return (assessment, text.to_string());
    }

    let explanation = explanation_without_assessment_line(&lines, assessment_index);
    // A label with nothing to back it is not a verdict the gate should act on.
    if explanation.is_empty() {
        return (FactCheckAssessment::ResponseFailed, text.to_string());
    }
    (assessment, explanation)
}

/// Every line of the reply except the assessment line, with the first `notes:` key (and any block
/// indicator after it) removed and the block under it dedented. Nothing else is dropped: text a
/// model puts before the key, or between the label and the key, stays in the explanation.
fn explanation_without_assessment_line(lines: &[&str], assessment_index: usize) -> String {
    let other_lines: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != assessment_index)
        .map(|(_, line)| *line)
        .collect();
    let Some(notes_index) = other_lines
        .iter()
        .position(|line| value_after_key(line, NOTES_KEY).is_some())
    else {
        return dedent(&other_lines).trim().to_string();
    };
    let inline = value_after_key(other_lines[notes_index], NOTES_KEY)
        .unwrap_or_default()
        .trim();
    let before = dedent(&other_lines[..notes_index]);
    let after = dedent(&other_lines[notes_index + 1..]);
    let inline = if is_block_scalar_indicator(inline) {
        ""
    } else if after.trim().is_empty() {
        strip_matching_quotes(inline)
    } else {
        inline
    };
    [before.trim(), inline, after.trim_end()]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

/// The rest of `line` after `key` at its start (ignoring leading space and case), or `None`.
fn value_after_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let line = line.trim_start();
    let head = line.get(..key.len())?;
    head.eq_ignore_ascii_case(key).then(|| &line[key.len()..])
}

/// The label is the first word after the key, so a trailing remark (`STRONG_EVIDENCE # ok`)
/// does not hide it.
fn assessment_from_label(raw_label: &str) -> FactCheckAssessment {
    let first_word = raw_label.split_whitespace().next().unwrap_or_default();
    let label = strip_matching_quotes(first_word);
    match label.to_ascii_uppercase().as_str() {
        "STRONG_EVIDENCE" => FactCheckAssessment::StrongEvidence,
        "SOME_QUESTIONABLE_POINTS" => FactCheckAssessment::SomeQuestionablePoints,
        "MANY_QUESTIONABLE_POINTS" => FactCheckAssessment::ManyQuestionablePoints,
        "FULL_FAILURE" => FactCheckAssessment::FullFailure,
        "NO_CHECKABLE_CLAIMS" => FactCheckAssessment::NoCheckableClaims,
        _ => FactCheckAssessment::ResponseFailed,
    }
}

/// `|`, `>`, with optional chomping (`-`/`+`) and indentation digit, as YAML block scalars write.
fn is_block_scalar_indicator(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some('|' | '>'))
        && chars.all(|c| matches!(c, '-' | '+') || c.is_ascii_digit())
}

/// `"text"` → `text`, only when the quotes wrap the whole value: `"A" and "B"` is kept as is.
fn strip_matching_quotes(value: &str) -> &str {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
            .filter(|inner| !inner.contains(quote))
        {
            return inner;
        }
    }
    value
}

/// Join `lines`, removing the indentation common to every non-blank line.
fn dedent(lines: &[&str]) -> String {
    let common_indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|line| line.get(common_indent..).unwrap_or("").trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_label_parses_with_an_inline_explanation() {
        for (raw, expected) in [
            ("STRONG_EVIDENCE", FactCheckAssessment::StrongEvidence),
            (
                "SOME_QUESTIONABLE_POINTS",
                FactCheckAssessment::SomeQuestionablePoints,
            ),
            (
                "MANY_QUESTIONABLE_POINTS",
                FactCheckAssessment::ManyQuestionablePoints,
            ),
            ("FULL_FAILURE", FactCheckAssessment::FullFailure),
            (
                "NO_CHECKABLE_CLAIMS",
                FactCheckAssessment::NoCheckableClaims,
            ),
        ] {
            let reply = format!("assessment: {raw}\nnotes: some notes here");
            assert_eq!(
                parse_fact_check_response(&reply),
                (expected, "some notes here".to_string()),
                "{raw}"
            );
        }
    }

    #[test]
    fn labels_are_case_insensitive_and_may_be_quoted() {
        let (assessment, notes) =
            parse_fact_check_response("Assessment: \"strong_evidence\"\nNotes: 'looks good'");
        assert_eq!(assessment, FactCheckAssessment::StrongEvidence);
        assert_eq!(notes, "looks good");
    }

    #[test]
    fn an_unknown_label_or_no_label_gives_response_failed_with_the_raw_text() {
        let unknown = "assessment: UNKNOWN_THING\nnotes: something";
        assert_eq!(
            parse_fact_check_response(unknown),
            (FactCheckAssessment::ResponseFailed, unknown.to_string())
        );
        let prose = "this is not yaml at all :::";
        assert_eq!(
            parse_fact_check_response(prose),
            (FactCheckAssessment::ResponseFailed, prose.to_string())
        );
    }

    #[test]
    fn colons_quotes_and_tags_in_the_explanation_survive() {
        let reply = "assessment: MANY_QUESTIONABLE_POINTS\n\
                     notes: \"Trial A: 3 hours\" is too high. #blue light is one cause among many.";
        let (assessment, notes) = parse_fact_check_response(reply);
        assert_eq!(assessment, FactCheckAssessment::ManyQuestionablePoints);
        assert_eq!(
            notes,
            "\"Trial A: 3 hours\" is too high. #blue light is one cause among many."
        );
    }

    #[test]
    fn block_explanations_keep_every_paragraph_including_key_like_lines() {
        let reply = "assessment: FULL_FAILURE\nnotes: |\n  First problem: the dose.\n\n  \
                     Source: none given.\n    - indented detail";
        let (assessment, notes) = parse_fact_check_response(reply);
        assert_eq!(assessment, FactCheckAssessment::FullFailure);
        assert_eq!(
            notes,
            "First problem: the dose.\n\nSource: none given.\n  - indented detail"
        );
    }

    #[test]
    fn unindented_and_folded_blocks_and_inline_text_with_continuation_parse() {
        let (_, notes) =
            parse_fact_check_response("assessment: STRONG_EVIDENCE\nnotes: >-\nAll good.");
        assert_eq!(notes, "All good.");
        let (_, notes) =
            parse_fact_check_response("assessment: STRONG_EVIDENCE\nnotes: First.\nSecond: more.");
        assert_eq!(notes, "First.\nSecond: more.");
    }

    #[test]
    fn a_label_without_a_notes_key_keeps_the_following_text() {
        let (assessment, notes) =
            parse_fact_check_response("assessment: SOME_QUESTIONABLE_POINTS\n\nThe date is off.");
        assert_eq!(assessment, FactCheckAssessment::SomeQuestionablePoints);
        assert_eq!(notes, "The date is off.");
    }

    #[test]
    fn text_around_the_keys_is_kept_and_a_bare_label_fails_closed() {
        let (assessment, notes) =
            parse_fact_check_response("notes: Claim 2 has no source.\nassessment: FULL_FAILURE");
        assert_eq!(assessment, FactCheckAssessment::FullFailure);
        assert_eq!(notes, "Claim 2 has no source.");
        let (_, notes) = parse_fact_check_response(
            "assessment: SOME_QUESTIONABLE_POINTS\nThe date is off.\nnotes: Otherwise fine.",
        );
        assert_eq!(notes, "The date is off.\nOtherwise fine.");
        let bare = "assessment: STRONG_EVIDENCE";
        assert_eq!(
            parse_fact_check_response(bare),
            (FactCheckAssessment::ResponseFailed, bare.to_string())
        );
    }

    #[test]
    fn quotes_inside_a_one_line_explanation_and_remarks_after_the_label_are_kept_apart() {
        let (assessment, notes) = parse_fact_check_response(
            "assessment: MANY_QUESTIONABLE_POINTS # see below\nnotes: \"Trial A\" and \"Trial B\"",
        );
        assert_eq!(assessment, FactCheckAssessment::ManyQuestionablePoints);
        assert_eq!(notes, "\"Trial A\" and \"Trial B\"");
    }

    #[test]
    fn a_fenced_reply_parses() {
        let fenced = "```yaml\nassessment: FULL_FAILURE\nnotes: bad claims\n```";
        assert_eq!(
            parse_fact_check_response(fenced),
            (FactCheckAssessment::FullFailure, "bad claims".to_string())
        );
    }
}
