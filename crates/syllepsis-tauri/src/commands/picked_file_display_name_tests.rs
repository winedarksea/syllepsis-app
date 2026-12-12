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
        sanitized_picked_file_stem("  ..trip.png").as_deref(),
        Some("trip")
    );
}

#[test]
fn bidi_and_zero_width_format_characters_are_stripped() {
    assert_eq!(
        sanitized_picked_file_stem(
            "\u{FEFF}wave\u{200B}-\u{200F}probe\u{202E}gnp\u{2066}\u{2069}.png"
        )
        .as_deref(),
        Some("wave-probegnp")
    );
    assert_eq!(
        sanitized_picked_file_stem("\u{202A}\u{202C}\u{200D}.png"),
        None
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
    for unusable in [
        "",
        "   ",
        "///",
        "..",
        " . ",
        ".png",
        " .png",
        "  .hidden  ",
        "\u{7}\u{1b}",
    ] {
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

#[test]
fn a_display_name_that_only_repeats_the_uri_id_is_not_a_file_name() {
    let photo_picker_uri =
        "content://media/picker/0/com.android.providers.media.photopicker/media/1000000011";
    assert!(display_name_is_the_uri_id("1000000011", photo_picker_uri));
    assert!(display_name_is_the_uri_id(
        "1000000011.png",
        photo_picker_uri
    ));
    assert!(!display_name_is_the_uri_id(
        "wave-probe.png",
        photo_picker_uri
    ));
    assert!(!display_name_is_the_uri_id(
        "wave-probe.png",
        "content://com.android.externalstorage.documents/document/primary%3ADownload%2Fwave-probe.png"
    ));
}
