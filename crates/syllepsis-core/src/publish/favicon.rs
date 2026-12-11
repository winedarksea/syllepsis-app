//! The book's cover emoji as a favicon: an inline SVG `data:` URI, so published pages and the
//! single-file export need no extra icon file.

use crate::publish::escape_html;

/// The emoji is drawn as SVG text filling a 100×100 box; `.9em` puts the baseline so the glyph
/// sits inside the box rather than above it.
const EMOJI_FAVICON_SVG_PREFIX: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" \
viewBox=\"0 0 100 100\"><text y=\".9em\" font-size=\"90\">";
const EMOJI_FAVICON_SVG_SUFFIX: &str = "</text></svg>";

/// `href` for `<link rel="icon">` showing `emoji`. The emoji is XML-escaped inside the SVG and
/// the whole SVG percent-encoded, so the result is plain ASCII with no quote or angle bracket and
/// is safe in an HTML attribute whatever the (possibly hand-edited) emoji contains.
pub fn emoji_favicon_href(emoji: &str) -> String {
    let svg = format!(
        "{EMOJI_FAVICON_SVG_PREFIX}{}{EMOJI_FAVICON_SVG_SUFFIX}",
        escape_html(emoji)
    );
    format!("data:image/svg+xml,{}", percent_encode_for_data_uri(&svg))
}

/// The `<link rel="icon">` head line for `icon_href`, or nothing when there is no icon.
pub fn icon_link_tag(icon_href: Option<&str>) -> String {
    icon_href
        .map(|href| format!("<link rel=\"icon\" href=\"{}\">\n", escape_html(href)))
        .unwrap_or_default()
}

/// Percent-encodes every byte except RFC 3986 unreserved characters.
fn percent_encode_for_data_uri(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favicon_href_is_an_ascii_svg_data_uri_without_attribute_breaking_characters() {
        let href = emoji_favicon_href("🌲");
        assert!(
            href.starts_with("data:image/svg+xml,%3Csvg%20xmlns"),
            "{href}"
        );
        assert!(href.contains("%F0%9F%8C%B2"), "{href}");
        assert!(href.is_ascii());
        assert!(!href.contains(['"', '<', '>', '\'', ' ']));
    }

    #[test]
    fn markup_in_the_emoji_is_escaped_before_encoding() {
        let href = emoji_favicon_href("<\"");
        // `&lt;` and `&quot;`, percent-encoded: the SVG text stays text.
        assert!(href.contains("%26lt%3B%26quot%3B"), "{href}");
    }

    #[test]
    fn icon_link_tag_is_empty_without_an_icon() {
        assert_eq!(icon_link_tag(None), "");
        assert_eq!(
            icon_link_tag(Some("data:x")),
            "<link rel=\"icon\" href=\"data:x\">\n"
        );
    }
}
