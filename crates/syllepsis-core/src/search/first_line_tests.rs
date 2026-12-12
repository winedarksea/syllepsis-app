use super::*;

#[test]
fn first_line_skips_blank_lines_and_strips_heading_marker() {
    assert_eq!(
        first_plain_text_line("\n\n# Hello world\nmore"),
        "Hello world"
    );
}

#[test]
fn first_line_strips_bullets_and_emphasis() {
    assert_eq!(
        first_plain_text_line("- a **bold** and _soft_ [link](http://x)"),
        "a bold and soft link"
    );
    assert_eq!(first_plain_text_line("1. numbered item"), "numbered item");
}

#[test]
fn first_line_ignores_comments_and_syntax_only_lines() {
    assert_eq!(
        first_plain_text_line("%%private note%%\n---\nVisible text"),
        "Visible text"
    );
    assert_eq!(first_plain_text_line("%%only a comment%%"), "");
}

#[test]
fn first_line_skips_image_alt_text() {
    assert_eq!(
        first_plain_text_line("![a photo of the porch](porch.jpg)\nThe porch"),
        "The porch"
    );
}

#[test]
fn first_line_of_setext_heading_is_the_heading_text() {
    assert_eq!(
        first_plain_text_line("Porch repairs\n=============\nbody"),
        "Porch repairs"
    );
}

#[test]
fn first_line_takes_fenced_content_raw_and_skips_fence_lines() {
    assert_eq!(
        first_plain_text_line("```rust\n# not a heading *x*\n```"),
        "# not a heading *x*"
    );
    // A shorter or different-char fence line does not close the block.
    assert_eq!(first_plain_text_line("~~~~\n```\n\n~~~~\nafter"), "```");
    assert_eq!(first_plain_text_line("```\n\n```\n**after**"), "after");
}

#[test]
fn first_line_masks_cloze_answers() {
    assert_eq!(
        first_plain_text_line("The capital is ||Paris|| of course"),
        "The capital is … of course"
    );
}

#[test]
fn first_line_is_capped_by_the_named_limit_without_trailing_space() {
    let long_line = "word ".repeat(100);
    let capped = first_plain_text_line(&long_line);
    assert!(capped.chars().count() <= SEARCH_HIT_FIRST_LINE_MAX_CHARS);
    assert!(!capped.ends_with(' '));
    // 120 chars of "word " ends on a space, which is trimmed.
    assert_eq!(capped.chars().count(), SEARCH_HIT_FIRST_LINE_MAX_CHARS - 1);
}

#[test]
fn first_line_cap_keeps_cjk_chars_whole() {
    let cjk = "漢".repeat(SEARCH_HIT_FIRST_LINE_MAX_CHARS + 10);
    assert_eq!(
        first_plain_text_line(&cjk),
        "漢".repeat(SEARCH_HIT_FIRST_LINE_MAX_CHARS)
    );
}

#[test]
fn first_line_cap_never_splits_an_emoji_grapheme() {
    // A family emoji is one grapheme of several chars (ZWJ sequence).
    let family = "👨‍👩‍👧";
    let family_chars = family.chars().count();
    let body = "a".repeat(SEARCH_HIT_FIRST_LINE_MAX_CHARS - 1) + family;
    let capped = first_plain_text_line(&body);
    assert!(family_chars > 1);
    assert_eq!(capped, "a".repeat(SEARCH_HIT_FIRST_LINE_MAX_CHARS - 1));
}
