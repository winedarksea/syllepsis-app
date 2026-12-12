//! Turn the display name a content provider reports for a picked file into a safe file stem for
//! its localized copy. The stem becomes the default title and `original_filename` of an imported
//! picture, so "wave-probe.png" should become a note titled "wave-probe".
//!
//! The name is provider-supplied text (any app can be a DocumentsProvider), so it is treated as
//! untrusted: it must not be able to move the copy out of its folder or carry control characters
//! into a note title.

/// Used when the lookup fails or leaves nothing usable.
pub(crate) const PICKED_IMAGE_FALLBACK_FILE_STEM: &str = "Picked image";
/// Android filesystems cap a file name at 255 bytes; this leaves room for the extension and
/// keeps the resulting note title readable.
pub(crate) const MAXIMUM_PICKED_FILE_STEM_BYTES: usize = 120;

const PATH_SEPARATORS: [char; 2] = ['/', '\\'];
/// Zero-width and bidi format characters (Unicode category Cf, which `char::is_control` misses).
/// Bidi overrides can make "gnp.exe" render as "exe.png" in a title, and zero-width ones make
/// names that look identical differ.
const INVISIBLE_FORMAT_CHARACTER_RANGES: [(char, char); 4] = [
    ('\u{200B}', '\u{200F}'),
    ('\u{202A}', '\u{202E}'),
    ('\u{2066}', '\u{2069}'),
    ('\u{FEFF}', '\u{FEFF}'),
];

fn is_unsafe_file_stem_character(character: char) -> bool {
    PATH_SEPARATORS.contains(&character)
        || character.is_control()
        || INVISIBLE_FORMAT_CHARACTER_RANGES
            .iter()
            .any(|&(first, last)| (first..=last).contains(&character))
}

/// The sanitized stem of `display_name`, or `None` when nothing usable remains. The extension is
/// dropped because the copy's extension comes from sniffing the bytes, not from the provider.
pub(crate) fn sanitized_picked_file_stem(display_name: &str) -> Option<String> {
    let without_unsafe_characters: String = display_name
        .chars()
        .filter(|&character| !is_unsafe_file_stem_character(character))
        .collect();
    // A name that is only an extension (".png") has no stem to use, so it falls back.
    let stem = match without_unsafe_characters.rsplit_once('.') {
        Some((before_extension, _)) => before_extension,
        None => without_unsafe_characters.as_str(),
    };
    // Dots are trimmed too: a stem of "." or ".." would read as a directory reference, and a
    // leading dot would hide the copy.
    let trimmed = trim_file_stem(stem);
    let capped = trim_file_stem(truncate_at_char_boundary(
        trimmed,
        MAXIMUM_PICKED_FILE_STEM_BYTES,
    ));
    (!capped.is_empty()).then(|| capped.to_string())
}

/// The stem for a picked image's copy: the sanitized display name, else the neutral fallback.
pub(crate) fn picked_image_copy_stem(display_name: Option<&str>) -> String {
    display_name
        .and_then(sanitized_picked_file_stem)
        .unwrap_or_else(|| PICKED_IMAGE_FALLBACK_FILE_STEM.to_string())
}

/// Whether `display_name` only repeats the content URI's last path segment. The Android photo
/// picker reports its opaque media id there ("1000000011") instead of the file name, and a note
/// titled with that id is worse than the neutral fallback.
pub(crate) fn display_name_is_the_uri_id(display_name: &str, content_uri: &str) -> bool {
    let uri_last_segment = content_uri
        .split(['?', '#'])
        .next()
        .and_then(|path| path.rsplit('/').next())
        .unwrap_or_default();
    !uri_last_segment.is_empty()
        && sanitized_picked_file_stem(display_name).as_deref() == Some(uri_last_segment)
}

fn trim_file_stem(stem: &str) -> &str {
    stem.trim_matches(|character: char| character.is_whitespace() || character == '.')
}

fn truncate_at_char_boundary(text: &str, maximum_bytes: usize) -> &str {
    if text.len() <= maximum_bytes {
        return text;
    }
    let mut boundary = maximum_bytes;
    while !text.is_char_boundary(boundary) {
        boundary -= 1;
    }
    &text[..boundary]
}

#[cfg(test)]
#[path = "picked_file_display_name_tests.rs"]
mod tests;
