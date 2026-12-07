use super::*;

fn cfg(min: usize, max: usize, max_count: usize) -> PassageConfig {
    PassageConfig {
        min_passage_words: min,
        max_passage_words: max,
        max_passages_per_note: max_count,
        ..PassageConfig::default()
    }
}

fn words(prefix: &str, count: usize) -> String {
    (0..count)
        .map(|index| format!("{prefix}{index}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn blank_lines_separate_passages_and_ranges_point_into_the_body() {
    let body = format!("{}\n\n{}\n", words("a", 5), words("b", 5));
    let passages = segment_passages(&body, &cfg(2, 100, 64));
    assert_eq!(passages.len(), 2);
    for passage in &passages {
        assert_eq!(&body[passage.byte_start..passage.byte_end], passage.text);
    }
    assert!(passages[0].text.starts_with("a0"));
    assert!(passages[1].text.starts_with("b0"));
}

#[test]
fn a_single_paragraph_stores_no_passages() {
    assert!(segment_passages(&words("a", 30), &cfg(2, 100, 64)).is_empty());
    assert!(segment_passages("   \n\n  ", &cfg(2, 100, 64)).is_empty());
}

#[test]
fn short_paragraphs_merge_into_their_neighbours() {
    let body = format!(
        "{}\n\n{}\n\n{}\n\n{}",
        words("a", 2),
        words("b", 10),
        words("c", 10),
        words("d", 1)
    );
    let passages = segment_passages(&body, &cfg(5, 100, 64));
    assert_eq!(passages.len(), 2);
    assert!(passages[0].text.starts_with("a0") && passages[0].text.ends_with("b9"));
    assert!(passages[1].text.starts_with("c0") && passages[1].text.ends_with("d0"));
}

#[test]
fn long_paragraphs_split_into_near_equal_disjoint_pieces() {
    let body = words("w", 23);
    let passages = segment_passages(&body, &cfg(1, 10, 64));
    let counts: Vec<usize> = passages
        .iter()
        .map(|passage| passage.text.split_whitespace().count())
        .collect();
    assert_eq!(counts, vec![8, 8, 7]);
    for pair in passages.windows(2) {
        assert!(pair[0].byte_end <= pair[1].byte_start);
    }
}

#[test]
fn too_many_passages_merge_smallest_adjacent_pairs_first() {
    let body = [3, 3, 9, 9, 9]
        .iter()
        .enumerate()
        .map(|(index, count)| words(&format!("p{index}x"), *count))
        .collect::<Vec<_>>()
        .join("\n\n");
    let passages = segment_passages(&body, &cfg(1, 100, 4));
    assert_eq!(passages.len(), 4);
    assert!(passages[0].text.starts_with("p0x0") && passages[0].text.ends_with("p1x2"));
}

#[test]
fn comments_are_dropped_from_text_but_ranges_stay_in_the_original_body() {
    let body = format!(
        "%%private%% {} %%aside%%\n\n{}\n\n%%trailing note%%",
        words("a", 4),
        words("b", 4)
    );
    let passages = segment_passages(&body, &cfg(1, 100, 64));
    assert_eq!(passages.len(), 2);
    assert!(!passages[0].text.contains("private"));
    assert!(!passages[0].text.contains("aside"));
    assert_eq!(passages[0].text, words("a", 4));
    assert_eq!(
        &body[passages[0].byte_start..passages[0].byte_end],
        words("a", 4)
    );
    assert_eq!(
        &body[passages[1].byte_start..passages[1].byte_end],
        words("b", 4)
    );
}

#[test]
fn a_comment_inside_a_passage_stays_inside_its_range() {
    let body = format!("one %%hidden%% two three\n\n{}", words("b", 3));
    let passages = segment_passages(&body, &cfg(1, 100, 64));
    assert_eq!(passages[0].text, "one  two three");
    assert_eq!(
        &body[passages[0].byte_start..passages[0].byte_end],
        "one %%hidden%% two three"
    );
}

#[test]
fn multibyte_text_maps_to_char_boundaries() {
    let body = "é café naïve %%x%% déjà\n\nüber straße ñandú";
    let passages = segment_passages(body, &cfg(1, 2, 64));
    assert!(passages.len() >= 2);
    for passage in &passages {
        assert!(body.is_char_boundary(passage.byte_start));
        assert!(body.is_char_boundary(passage.byte_end));
    }
}

#[test]
fn many_tiny_paragraphs_merge_down_to_the_cap_quickly() {
    // 30k one-word paragraphs: enough to expose quadratic merging, few enough that 64
    // passages stay under the context word ceiling.
    let body = (0..30_000)
        .map(|index| format!("w{index}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let started = std::time::Instant::now();
    let passages = segment_passages(&body, &cfg(1, 20, 64));
    assert_eq!(passages.len(), 64);
    for pair in passages.windows(2) {
        assert!(pair[0].byte_end <= pair[1].byte_start);
    }
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "merging must not be quadratic"
    );
}

#[test]
fn no_merge_forms_a_passage_over_the_context_word_ceiling() {
    let body = (0..5)
        .map(|index| words(&format!("p{index}x"), 600))
        .collect::<Vec<_>>()
        .join("\n\n");
    let passages = segment_passages(&body, &cfg(1, 1_000, 2));
    assert_eq!(
        passages.len(),
        5,
        "1200-word merges would not fit the context"
    );
    let huge = words("w", 5_000);
    for passage in segment_passages(&huge, &cfg(1, 50_000, 2)) {
        assert!(passage.text.split_whitespace().count() <= MAX_PASSAGE_WORDS_WITHIN_CONTEXT);
    }
}
