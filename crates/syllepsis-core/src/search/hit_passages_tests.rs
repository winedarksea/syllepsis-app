use super::*;
use crate::embeddings::quantized::QuantizedEmbedding;
use crate::search::passage_quotes::QUOTE_MAX_CHARS;

const JOURNAL_BODY: &str = "Setup notes before any trial.\n\n\
## Trial 14\n\n\
The microphone sat at a steep mounting angle. Results were noisy.\n\n\
## Trial 17\n\n\
We repeated the mounting angle from trial 14, then changed the *mounting* bracket.\n\n\
## Trial 18\n\n\
Nothing else to report.";

fn passages(body: &str, query: &str, max_passages: usize) -> Vec<SearchHitPassage> {
    hit_passages(body, query, None, None, max_passages)
}

#[test]
fn literal_passages_rank_paragraphs_with_more_query_words_first_and_name_their_heading() {
    let found = passages(JOURNAL_BODY, "mounting angle bracket", 3);
    assert_eq!(found.len(), 2);
    // Trial 17 holds all three words; Trial 14 holds two.
    assert_eq!(found[0].heading.as_deref(), Some("Trial 17"));
    assert_eq!(found[1].heading.as_deref(), Some("Trial 14"));
    assert!(found
        .iter()
        .all(|passage| passage.match_kind == PassageMatchKind::Literal));
    assert_eq!(
        found[1].quote,
        "The microphone sat at a steep mounting angle."
    );
}

#[test]
fn passages_respect_the_per_hit_limit_and_zero_turns_them_off() {
    assert_eq!(passages(JOURNAL_BODY, "mounting", 1).len(), 1);
    assert!(passages(JOURNAL_BODY, "mounting", 0).is_empty());
}

#[test]
fn equal_matches_keep_reading_order() {
    let body = "First alpha here.\n\nSecond alpha there.";
    let found = passages(body, "alpha", 2);
    assert_eq!(found[0].quote, "First alpha here.");
    assert_eq!(found[1].quote, "Second alpha there.");
    assert_eq!(found[0].heading, None);
}

#[test]
fn quotes_are_rendered_text_without_markdown_or_comments() {
    let body = "See [the manual](https://example.com) %%private aside%% for the torque value.";
    let found = passages(body, "torque", 2);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].quote, "for the torque value.");
    assert!(!found[0].excerpt.contains("https://"));
    assert!(!found[0].excerpt.contains("private aside"));
    assert!(found[0].excerpt.contains("the manual"));
    assert!(passages(body, "aside", 2).is_empty());
}

#[test]
fn a_long_sentence_is_quoted_around_the_match_at_word_boundaries() {
    let filler = "word ".repeat(80);
    let body = format!("{filler}needle {filler}");
    let found = passages(&body, "needle", 1);
    let quote = &found[0].quote;
    assert!(quote.contains("needle"));
    assert!(quote.chars().count() <= QUOTE_MAX_CHARS);
    assert!(quote
        .split_whitespace()
        .all(|token| token == "word" || token == "needle"));
    assert!(body.contains(quote.as_str()));
}

#[test]
fn unicode_case_folding_keeps_quotes_on_char_boundaries() {
    let body = "İstanbul ÖLÇÜM değeri kaydedildi. Sonra durduk.";
    let found = passages(body, "ölçüm", 1);
    assert_eq!(found[0].quote, "İstanbul ÖLÇÜM değeri kaydedildi.");
}

#[test]
fn table_cells_and_untitled_notes_yield_passages() {
    let body = "| trial | angle |\n|---|---|\n| 14 | steep mounting |\n";
    let found = passages(body, "mounting", 2);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].quote, "steep mounting");
    assert_eq!(found[0].heading, None);
}

#[test]
fn a_stopword_only_or_title_only_query_has_no_literal_passage() {
    assert!(passages(JOURNAL_BODY, "zzzunknown", 2).is_empty());
}

fn unit(values: Vec<f32>) -> QuantizedEmbedding {
    QuantizedEmbedding::quantize(&Embedding::new(values).normalized())
}

/// Passage vectors over JOURNAL_BODY's two trial paragraphs, pointing along different axes.
fn journal_passage_vectors() -> PassageVectors {
    let trial_14 = JOURNAL_BODY.find("## Trial 14").unwrap();
    let trial_17 = JOURNAL_BODY.find("## Trial 17").unwrap();
    let trial_18 = JOURNAL_BODY.find("## Trial 18").unwrap();
    let mut vectors = PassageVectors::with_capacity(3, 2);
    vectors.push(
        trial_14 as u32,
        trial_17 as u32,
        unit(vec![1.0, 0.0, 0.0]).view(),
    );
    vectors.push(
        trial_17 as u32,
        trial_18 as u32,
        unit(vec![0.0, 1.0, 0.0]).view(),
    );
    vectors
}

#[test]
fn a_meaning_only_hit_quotes_its_closest_fresh_passage() {
    let vectors = journal_passage_vectors();
    let query = Embedding::new(vec![0.1, 0.9, 0.0]).normalized();
    let found = hit_passages(
        JOURNAL_BODY,
        "sensor placement",
        Some(&vectors),
        Some(&query),
        3,
    );
    assert_eq!(found.len(), MEANING_PASSAGES_PER_HIT);
    assert_eq!(found[0].match_kind, PassageMatchKind::Meaning);
    assert_eq!(found[0].heading.as_deref(), Some("Trial 17"));
    // The heading is reported as the heading; the quote and excerpt come from the paragraph.
    assert_eq!(
        found[0].quote,
        "We repeated the mounting angle from trial 14, then changed the"
    );
    assert!(found[0]
        .excerpt
        .starts_with("We repeated the mounting angle"));
}

#[test]
fn literal_matches_win_over_meaning() {
    let vectors = journal_passage_vectors();
    let query = Embedding::new(vec![0.0, 1.0, 0.0]);
    let found = hit_passages(JOURNAL_BODY, "microphone", Some(&vectors), Some(&query), 3);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].match_kind, PassageMatchKind::Literal);
    assert_eq!(found[0].heading.as_deref(), Some("Trial 14"));
}

#[test]
fn no_meaning_passage_without_fresh_vectors_or_with_only_opposed_ones() {
    let query = Embedding::new(vec![0.0, 1.0, 0.0]);
    assert!(hit_passages(JOURNAL_BODY, "placement", None, Some(&query), 3).is_empty());
    let vectors = journal_passage_vectors();
    let opposed = Embedding::new(vec![0.0, 0.0, 1.0]);
    assert!(hit_passages(JOURNAL_BODY, "placement", Some(&vectors), Some(&opposed), 3).is_empty());
    let wrong_width = Embedding::new(vec![1.0, 0.0]);
    assert!(hit_passages(
        JOURNAL_BODY,
        "placement",
        Some(&vectors),
        Some(&wrong_width),
        3
    )
    .is_empty());
}

#[test]
fn a_passage_range_off_a_char_boundary_yields_nothing() {
    let body = "é paragraph one.\n\nSecond paragraph.";
    let mut vectors = PassageVectors::with_capacity(3, 1);
    vectors.push(1, body.len() as u32, unit(vec![1.0, 0.0, 0.0]).view());
    let query = Embedding::new(vec![1.0, 0.0, 0.0]);
    assert!(hit_passages(body, "placement", Some(&vectors), Some(&query), 2).is_empty());
}

#[test]
fn a_quote_never_spans_a_removed_comment_so_find_can_locate_it() {
    let body = "The pump %%check later%% failed at noon.";
    let before_comment = passages(body, "pump", 1);
    assert_eq!(before_comment[0].quote, "The pump");
    let after_comment = passages(body, "failed", 1);
    assert_eq!(after_comment[0].quote, "failed at noon.");
    assert!(body.contains(before_comment[0].quote.as_str()));
}

#[test]
fn a_word_cut_in_two_by_a_comment_has_no_locatable_quote_and_no_passage() {
    assert!(passages("The pu%%x%%mp station runs.", "pump", 2).is_empty());
}

#[test]
fn quotes_around_escapes_and_entities_are_verbatim_markdown() {
    for body in [
        r"Cost is 5\* per unit of torque here.",
        "Fish &amp; chips need torque too.",
        "A **torque** wrench & a [torque](x) gauge.",
    ] {
        let found = passages(body, "torque", 2);
        assert!(!found.is_empty(), "{body}");
        for passage in found {
            assert!(
                body.contains(passage.quote.as_str()),
                "{:?} is not in {body:?}",
                passage.quote
            );
        }
    }
}

#[test]
fn image_alt_text_never_yields_a_literal_passage() {
    let body = "![wiring diagram](w.png)\n\nUnrelated line.";
    assert!(passages(body, "wiring", 2).is_empty());
}

#[test]
fn greek_final_sigma_matches_whatever_its_case() {
    let upper = passages("ΟΔΟΣ ΚΛΕΙΣΤΗ.", "ΟΔΟΣ", 1);
    assert_eq!(upper.len(), 1);
    assert_eq!(upper[0].quote, "ΟΔΟΣ ΚΛΕΙΣΤΗ.");
    let lower = passages("η οδος κλειστη.", "ΟΔΟΣ", 1);
    assert_eq!(lower.len(), 1);
    assert_eq!(lower[0].quote, "η οδος κλειστη.");
}

/// One passage vector over `body[passage_start..]`, and a query pointing the same way.
fn whole_tail_passage(body: &str, passage_start: usize) -> (PassageVectors, Embedding) {
    let mut vectors = PassageVectors::with_capacity(3, 1);
    vectors.push(
        passage_start as u32,
        body.len() as u32,
        unit(vec![1.0, 0.0, 0.0]).view(),
    );
    (vectors, Embedding::new(vec![1.0, 0.0, 0.0]))
}

fn meaning_passages(body: &str, passage_start: usize) -> Vec<SearchHitPassage> {
    let (vectors, query) = whole_tail_passage(body, passage_start);
    hit_passages(body, "placement", Some(&vectors), Some(&query), 2)
}

#[test]
fn a_meaning_quote_skips_a_short_label_for_a_real_sentence() {
    let body = "## Repairs\n\n*Note:* the valve was replaced after the leak.";
    let found = meaning_passages(body, body.find("*Note").unwrap());
    assert_eq!(found[0].quote, "the valve was replaced after the leak.");
}

#[test]
fn a_meaning_quote_prefers_a_sentence_that_occurs_once_in_the_note() {
    let body = "Check the seals every day.\n\n## Repairs\n\n\
                Check the seals every day. The valve was replaced in May.";
    let found = meaning_passages(body, body.find("## Repairs").unwrap());
    assert_eq!(found[0].quote, "The valve was replaced in May.");
    assert_eq!(found[0].heading.as_deref(), Some("Repairs"));
}

#[test]
fn a_meaning_heading_ignores_headings_inside_comments() {
    let body = "## Real section\n\nIntro text here.\n\n%%\n# Old plan\n%%\n\n\
                Body text about the pump and its valves.";
    let found = meaning_passages(body, body.find("Body text").unwrap());
    assert_eq!(found[0].heading.as_deref(), Some("Real section"));
    assert_eq!(found[0].quote, "Body text about the pump and its valves.");
}

#[test]
fn passage_heading_slugs_count_only_headings_the_reader_sees() {
    // A repeated heading hidden in a comment must not turn the visible "Trial" into `trial-2`:
    // Read mode never renders the hidden one, so a link to `#trial-2` would miss.
    let body = "%%\n## Trial\n%%\n\n## Trial\n\nThe mounting angle drifted.\n\n\
                ## Trial\n\nThe mounting angle held.";
    let literal = passages(body, "drifted", 1);
    assert_eq!(literal[0].heading_slug.as_deref(), Some("trial"));
    let repeat = passages(body, "held", 1);
    assert_eq!(repeat[0].heading.as_deref(), Some("Trial"));
    assert_eq!(repeat[0].heading_slug.as_deref(), Some("trial-2"));
    let meaning = meaning_passages(body, body.find("The mounting angle held").unwrap());
    assert_eq!(meaning[0].heading_slug.as_deref(), Some("trial-2"));
}

#[test]
fn a_passage_above_the_first_heading_has_no_heading_slug() {
    let found = passages(JOURNAL_BODY, "setup", 1);
    assert_eq!(found[0].heading, None);
    assert_eq!(found[0].heading_slug, None);
}

/// The body text `passage_range` points at; the slice panics off a char boundary.
fn range_text<'body>(body: &'body str, passage: &SearchHitPassage) -> &'body str {
    let range = passage.passage_range.expect("every passage has a range");
    let text = &body[range.byte_start as usize..range.byte_end as usize];
    assert_eq!(passage.passage_fingerprint, Some(passage_fingerprint(text)));
    text
}

#[test]
fn the_passage_fingerprint_is_standard_fnv_1a_32() {
    // Published FNV-1a test vectors: a client reimplementing it can check against these.
    assert_eq!(passage_fingerprint(""), 0x811c_9dc5);
    assert_eq!(passage_fingerprint("a"), 0xe40c_292c);
    assert_eq!(passage_fingerprint("foobar"), 0xbf9c_f968);
}

/// Each passage's range holds its quote, the client's check that the range still fits.
fn literal_ranges<'body>(body: &'body str, query: &str) -> Vec<&'body str> {
    passages(body, query, 3)
        .iter()
        .map(|passage| {
            let text = range_text(body, passage);
            assert!(
                text.contains(passage.quote.as_str()),
                "{text:?} lacks quote {:?}",
                passage.quote
            );
            text
        })
        .collect()
}

#[test]
fn a_literal_range_runs_from_the_first_to_the_last_shown_character_of_its_paragraph() {
    let body = "# Specs\n\nSee *the* [torque](https://x.y) value **now**\n\nOther.";
    assert_eq!(
        literal_ranges(body, "torque"),
        vec!["See *the* [torque](https://x.y) value **now"]
    );
}

#[test]
fn a_literal_range_on_a_heading_skips_its_markers() {
    let body = "Intro.\n\n## Torque spec ##\n\nBody.";
    assert_eq!(literal_ranges(body, "torque"), vec!["Torque spec"]);
}

#[test]
fn a_literal_range_maps_back_over_removed_comments_and_leaves_edge_comments_out() {
    let body = "%%lead%%The pump %%check later%% failed at noon.%%tail%%\n\nNext.";
    assert_eq!(
        literal_ranges(body, "failed"),
        vec!["The pump %%check later%% failed at noon."]
    );
}

#[test]
fn a_literal_range_keeps_escapes_and_entities_whole() {
    let body = "\\*Starred\\* torque &amp; more &amp;\n\nNext.";
    assert_eq!(
        literal_ranges(body, "torque"),
        vec!["\\*Starred\\* torque &amp; more &amp;"]
    );
}

#[test]
fn literal_ranges_sit_on_char_boundaries_in_unicode_text() {
    let body = "Ölçüm değeri: İstanbul ölçümü.\n\n## Şehir\n\nİkinci paragraf ölçüm é.";
    assert_eq!(
        literal_ranges(body, "ölçüm"),
        vec!["Ölçüm değeri: İstanbul ölçümü.", "İkinci paragraf ölçüm é."]
    );
}

#[test]
fn a_repeated_paragraph_gets_the_range_of_its_own_occurrence() {
    let body = "## A\n\nThe valve leaked.\n\n## B\n\nThe valve leaked.";
    let found = passages(body, "valve", 2);
    assert_eq!(found[0].quote, found[1].quote);
    let first = found[0].passage_range.unwrap();
    let second = found[1].passage_range.unwrap();
    assert_eq!(first.byte_start as usize, body.find("The valve").unwrap());
    assert_eq!(second.byte_start as usize, body.rfind("The valve").unwrap());
    assert_eq!(range_text(body, &found[1]), "The valve leaked.");
}

#[test]
fn list_item_ranges_leave_out_list_and_task_markers_and_sub_items() {
    let body = "- [ ] fix the valve\n- [x] order seals\n  - spare valve kit\n";
    assert_eq!(
        literal_ranges(body, "valve"),
        vec!["fix the valve", "spare valve kit"]
    );
}

#[test]
fn code_block_and_table_cell_ranges_cover_only_their_text() {
    let code = "Before.\n\n```rust\nlet torque = 5;\n```\n";
    assert_eq!(literal_ranges(code, "torque"), vec!["let torque = 5;"]);
    let table = "| trial | angle |\n|---|---|\n| 14 | steep mounting |\n";
    assert_eq!(literal_ranges(table, "mounting"), vec!["steep mounting"]);
}

#[test]
fn a_literal_range_starting_or_ending_on_inline_code_leaves_its_backticks_out() {
    let body = "`torque` is set by `` spec`s ``\n\nNext.";
    assert_eq!(
        literal_ranges(body, "torque"),
        vec!["torque` is set by `` spec`s"]
    );
}

#[test]
fn a_meaning_range_covers_the_passage_below_its_heading() {
    let vectors = journal_passage_vectors();
    let query = Embedding::new(vec![0.1, 0.9, 0.0]).normalized();
    let found = hit_passages(JOURNAL_BODY, "placement", Some(&vectors), Some(&query), 3);
    assert_eq!(
        range_text(JOURNAL_BODY, &found[0]),
        "We repeated the mounting angle from trial 14, then changed the *mounting* bracket."
    );
}

#[test]
fn a_meaning_range_spans_several_blocks_and_comments_inside_them() {
    let body = "Lead.\n\n## Repairs\n\nThe first valve %%aside%% was replaced.\n\n\
                - item one\n- item two\n\nTail ends %%late note%%";
    let found = meaning_passages(body, body.find("## Repairs").unwrap());
    let text = range_text(body, &found[0]);
    assert_eq!(
        text,
        "The first valve %%aside%% was replaced.\n\n- item one\n- item two\n\nTail ends"
    );
    assert!(text.contains(found[0].quote.as_str()));
}
