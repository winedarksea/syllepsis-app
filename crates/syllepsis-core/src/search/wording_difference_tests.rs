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
