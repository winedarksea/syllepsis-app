//! Display-name sanitizing for picked-file copies.

use super::*;

#[test]
fn good_display_name_keeps_its_stem() {
    assert_eq!(
        sanitized_picked_file_stem("wave-probe.png").as_deref(),
        Some("wave-probe")
    );
    assert_eq!(
        sanitized_picked_file_stem("Holiday photo 2026.v2.jpeg").as_deref(),
        Some("Holiday photo 2026.v2")
    );
    assert_eq!(
        sanitized_picked_file_stem("no extension").as_deref(),
        Some("no extension")
    );
}

#[test]
fn separators_control_characters_and_dots_are_stripped() {
    assert_eq!(
        sanitized_picked_file_stem("../../etc/passwd.png").as_deref(),
        Some("etcpasswd")
    );
    assert_eq!(
        sanitized_picked_file_stem("dir\\sub/name\u{0}\n\t.png").as_deref(),
        Some("dirsubname")
    );
    assert_eq!(
        sanitized_picked_file_stem("  .hidden  ").as_deref(),
        Some("hidden")
    );
}

#[test]
fn too_long_display_name_is_capped_at_a_char_boundary() {
    let long_ascii = format!("{}.png", "a".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES * 2));
    let capped = sanitized_picked_file_stem(&long_ascii).unwrap();
    assert_eq!(capped, "a".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES));

    // Three-byte characters never split: the cap lands on the last whole character.
    let long_multibyte = "雪".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES);
    let capped = sanitized_picked_file_stem(&long_multibyte).unwrap();
    assert!(capped.len() <= MAXIMUM_PICKED_FILE_STEM_BYTES);
    assert!(capped.chars().all(|character| character == '雪'));

    // Whitespace exposed by the cut is trimmed.
    let space_at_cut = format!("{} tail", "b".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES - 1));
    assert_eq!(
        sanitized_picked_file_stem(&space_at_cut).unwrap(),
        "b".repeat(MAXIMUM_PICKED_FILE_STEM_BYTES - 1)
    );
}

#[test]
fn unusable_or_missing_display_names_fall_back() {
    for unusable in ["", "   ", "///", "..", " . ", "\u{7}\u{1b}"] {
        assert_eq!(sanitized_picked_file_stem(unusable), None, "{unusable:?}");
        assert_eq!(
            picked_image_copy_stem(Some(unusable)),
            PICKED_IMAGE_FALLBACK_FILE_STEM
        );
    }
    assert_eq!(
        picked_image_copy_stem(None),
        PICKED_IMAGE_FALLBACK_FILE_STEM
    );
}
