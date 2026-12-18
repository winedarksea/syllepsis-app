use super::*;

/// (own, other, is_value) of each difference.
fn texts(comparison: &WordingComparison) -> Vec<(&str, &str, bool)> {
    comparison
        .differences
        .iter()
        .map(|difference| {
            (
                difference.own_text.as_str(),
                difference.other_text.as_str(),
                difference.is_value,
            )
        })
        .collect()
}

fn slice(body: &str, range: PassageRange) -> &str {
    &body[range.byte_start as usize..range.byte_end as usize]
}

const OWN: &str = "Turning the head by **10°** was enough to resolve most confusions.";

#[test]
fn markup_case_and_punctuation_do_not_make_a_text_different() {
    let comparison = compare_wording(
        OWN,
        "- turning the head by 10° was\n  enough to resolve most confusions",
    );
    assert_eq!(comparison.relation, WordingRelation::SameText);
    assert!(comparison.differences.is_empty());
}

#[test]
fn a_changed_number_is_named_with_its_place_in_both_bodies() {
    let other = "Turning the head by 20° was enough to resolve most of the confusions.";
    let comparison = compare_wording(OWN, other);
    assert_eq!(comparison.relation, WordingRelation::DifferentValues);
    assert_eq!(
        texts(&comparison),
        [("10°", "20°", true), ("", "of the", false)]
    );
    let value = comparison.most_telling_difference().unwrap();
    assert_eq!(slice(OWN, value.own_range), "10°");
    assert_eq!(slice(other, value.other_range), "20°");
}

#[test]
fn the_longer_note_first_gives_the_same_differences_the_other_way_round() {
    let longer = format!(
        "{} And a closing remark about the chair.",
        OWN.replace("10", "20")
    );
    let comparison = compare_wording(&longer, OWN);
    assert_eq!(texts(&comparison), [("20°", "10°", true)]);
}

#[test]
fn a_note_inside_a_long_one_is_compared_with_the_stretch_that_holds_it() {
    let filler: String = (0..900).map(|index| format!("filler{index} ")).collect();
    let journal = format!("{filler}\n\n{OWN}\n\n{filler}");
    assert_eq!(
        compare_wording(OWN, &journal).relation,
        WordingRelation::ContainedText
    );
    let changed = compare_wording(&OWN.replace("enough", "sufficient"), &journal);
    assert_eq!(changed.relation, WordingRelation::SimilarWording);
    assert_eq!(texts(&changed), [("sufficient", "enough", false)]);
}

#[test]
fn a_first_or_last_word_that_differs_is_reported_without_the_text_around_the_stretch() {
    let comparison = compare_wording(
        "12 trials ran on Monday with 4 listeners",
        "We note that 14 trials ran on Monday with 5 people in the room and more to say",
    );
    assert_eq!(
        texts(&comparison),
        [("12", "14", true), ("4 listeners", "5 people", true)]
    );
}

#[test]
fn a_dropped_word_is_a_difference_and_unrelated_texts_have_none() {
    let dropped = compare_wording(
        "the cue was not audible in the booth",
        "the cue was audible in the booth",
    );
    assert_eq!(texts(&dropped), [("not", "", false)]);
    let unrelated = compare_wording("a b c d e f g", "one two three four five six seven eight");
    assert_eq!(unrelated.relation, WordingRelation::SimilarWording);
    assert!(unrelated.differences.is_empty());
    assert!(compare_wording("", "").differences.is_empty());
}

#[test]
fn signs_and_units_belong_to_a_value() {
    let comparison = compare_wording("gain set to -5 dB today", "gain set to 5 dB today");
    assert_eq!(texts(&comparison), [("-5", "5", true)]);
}

#[test]
fn text_comparison_marks_a_changed_value_in_both_texts() {
    let passage = "## Bracket\n\nThe bracket held at 10° after the retest.";
    let draft = "The bracket held at 12° after the retest.";
    let compared = compare_text_wording(passage, draft);
    assert_eq!(compared.compared_first_words_only, None);
    assert_eq!(
        compared.comparison.relation,
        WordingRelation::DifferentValues
    );
    let difference = compared.comparison.most_telling_difference().unwrap();
    assert_eq!(slice(passage, difference.own_range), "10°");
    assert_eq!(slice(draft, difference.other_range), "12°");
}

#[test]
fn text_comparison_says_when_a_draft_inside_a_longer_passage_is_the_same_words() {
    let compared = compare_text_wording(
        "Before. The bracket held at 10°. After it.",
        "the bracket held at 10°",
    );
    assert_eq!(compared.comparison.relation, WordingRelation::ContainedText);
    assert!(compared.comparison.differences.is_empty());
}

#[test]
fn text_comparison_reports_when_only_the_first_words_were_aligned() {
    let long_text = "word ".repeat(MAX_ALIGNED_OWN_WORDS + 5);
    let also_long = format!("{long_text} tail");
    let compared = compare_text_wording(&long_text, &also_long);
    assert_eq!(
        compared.compared_first_words_only,
        Some(MAX_ALIGNED_OWN_WORDS as u32)
    );
    let short = compare_text_wording("word word", &also_long);
    assert_eq!(short.compared_first_words_only, None);
}

#[test]
fn text_comparison_of_empty_text_has_nothing_to_mark() {
    let compared = compare_text_wording("", "Some draft words.");
    assert!(compared.comparison.differences.is_empty());
    assert_eq!(compared.compared_first_words_only, None);
}

#[test]
fn containment_is_not_scanned_past_its_bounds() {
    // Repeated words are the scan's worst case: every position matches all but the last word.
    let repeated = |count: usize| "pump ".repeat(count);
    let short = format!("{}valve", repeated(super::MAX_ALIGNED_OWN_WORDS - 1));
    let within_bound = format!("{}{short}", repeated(1_000));
    assert_eq!(
        compare_wording(&short, &within_bound).relation,
        WordingRelation::ContainedText
    );

    let past_bound = format!("{}{short}", repeated(super::MAX_CONTAINMENT_SCAN_WORDS));
    let started = std::time::Instant::now();
    let comparison = compare_text_wording(&short, &past_bound);
    assert_ne!(
        comparison.comparison.relation,
        WordingRelation::ContainedText
    );
    // Generous for a debug build; the unbounded scan took 600 × 20,600 word comparisons.
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}
