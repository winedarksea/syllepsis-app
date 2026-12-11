//! Safety of the markdown→HTML pipeline: raw HTML, link destinations, plugin output, and links to
//! unpublished notes.

use super::links::LinkMap;
use super::*;
use crate::config::PageMode;
use pulldown_cmark::Options;

fn publish_html(markdown: &str, link_map: &LinkMap) -> String {
    let ctx = LinkRewriteContext {
        link_map,
        current_page: "index.html",
        mode: PageMode::Single,
    };
    let mut html = String::new();
    push_html_for_publish(
        &mut html,
        markdown,
        Options::all(),
        &|_, _| None,
        Some(&ctx),
    );
    html
}

#[test]
fn publish_escapes_raw_block_and_inline_html() {
    let html = publish_html(
        "<script>alert(1)</script>\n\nhello <img src=x onerror=alert(2)> world",
        &LinkMap::new(),
    );
    assert!(!html.contains("<script>"), "got: {html}");
    assert!(!html.contains("<img"), "got: {html}");
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "got: {html}"
    );
    assert!(
        html.contains("&lt;img src=x onerror=alert(2)&gt;"),
        "got: {html}"
    );
}

#[test]
fn publish_keeps_host_note_anchors() {
    let html = publish_html(
        "<span id=\"cat-kitchen\"></span>\n\n<div id=\"note-a-01jh5k3q2x9y8w7v6t5s4r3q2p\"></div>\n\nText <span id=\"note-b-01jh5k9z8y7x6w5v4t3s2r1q0n\"></span>joined.",
        &LinkMap::new(),
    );
    assert!(
        html.contains("<span id=\"cat-kitchen\"></span>"),
        "got: {html}"
    );
    assert!(
        html.contains("<div id=\"note-a-01jh5k3q2x9y8w7v6t5s4r3q2p\"></div>"),
        "got: {html}"
    );
    assert!(
        html.contains("<span id=\"note-b-01jh5k9z8y7x6w5v4t3s2r1q0n\"></span>joined."),
        "got: {html}"
    );
}

#[test]
fn anchor_lookalike_with_extra_attributes_is_escaped() {
    let html = publish_html(
        "<span id=\"x\" onclick=\"alert(1)\"></span>",
        &LinkMap::new(),
    );
    assert!(!html.contains("<span"), "got: {html}");
}

#[test]
fn export_escapes_raw_html() {
    let html = build_export_html(
        "T",
        "<iframe src=\"https://evil\"></iframe>",
        &|_, _| None,
        &|_| None,
        None,
    );
    assert!(!html.contains("<iframe"), "got: {html}");
}

#[test]
fn disallowed_link_schemes_render_label_only() {
    let html = publish_html(
        "[a](javascript:alert(1)) [b]( JaVaScRiPt:alert(1)) [c](data:text/html,x) [d](vbscript:x) <javascript:alert(3)>",
        &LinkMap::new(),
    );
    assert!(
        !html.to_ascii_lowercase().contains("href=\"javascript"),
        "got: {html}"
    );
    assert!(!html.contains("href=\"data:"), "got: {html}");
    assert!(!html.contains("href=\"vbscript:"), "got: {html}");
    assert_eq!(html.matches("<a ").count(), 0, "got: {html}");
    assert!(
        html.contains(">a") || html.contains(" a "),
        "label kept: {html}"
    );
}

#[test]
fn safe_link_destinations_are_kept() {
    let html = publish_html(
        "[h](https://example.com) [p](http://example.com) [m](mailto:a@b.c) [r](other/page.html) [f](#sec)",
        &LinkMap::new(),
    );
    for href in [
        "https://example.com",
        "http://example.com",
        "mailto:a@b.c",
        "other/page.html",
        "#sec",
    ] {
        assert!(
            html.contains(&format!("href=\"{href}\"")),
            "{href} missing: {html}"
        );
    }
}

#[test]
fn image_with_javascript_source_is_dropped_but_alt_text_kept() {
    let html = publish_html("![alt words](javascript:alert(1))", &LinkMap::new());
    assert!(!html.contains("<img"), "got: {html}");
    assert!(html.contains("alt words"), "got: {html}");
}

#[test]
fn note_preview_still_allows_app_links_but_not_javascript() {
    let mut html = String::new();
    push_html_with_plugins(
        &mut html,
        "[n](syllepsis://note/note-x-01jh5k3q2x9y8w7v6t5s4r3q2p) [j](javascript:alert(1))",
        Options::empty(),
        &|_, _| None,
    );
    assert!(html.contains("href=\"syllepsis://note/"), "got: {html}");
    assert!(!html.contains("javascript"), "got: {html}");
}

#[test]
fn plugin_html_is_sanitized_but_highlight_markup_survives() {
    let mut html = String::new();
    push_html_with_plugins(&mut html, "```python\nx\n```", Options::empty(), &|_, _| {
        Some(
                "<pre class=\"plugin-codeblock\" data-language=\"python\"><code><span class=\"tok-kw\">def</span>\
                 <img src=x onerror=alert(1)><script>alert(2)</script><a href=\"javascript:x\">l</a></code></pre>"
                    .to_string(),
            )
    });
    assert!(
        html.contains("<pre class=\"plugin-codeblock\" data-language=\"python\">"),
        "got: {html}"
    );
    assert!(
        html.contains("<span class=\"tok-kw\">def</span>"),
        "got: {html}"
    );
    assert!(!html.contains("onerror"), "got: {html}");
    assert!(!html.contains("<script"), "got: {html}");
    assert!(!html.contains("alert(2)"), "got: {html}");
    assert!(!html.contains("javascript"), "got: {html}");
    assert!(
        html.contains("syl-plugin-render--code-block"),
        "host wrapper kept: {html}"
    );
}

#[test]
fn unpublished_note_link_renders_placeholder_including_autolinks_and_bare_urls() {
    let gone = "note-confidential-plan-01jh5k9z8y7x6w5v4t3s2r1q0n";
    let html = publish_html(
        &format!(
            "- [Confidential plan](syllepsis://note/{gone})\n\n<syllepsis://note/{gone}>\n\nbare syllepsis://note/{gone} text"
        ),
        &LinkMap::new(),
    );
    assert!(!html.contains("Confidential plan"), "got: {html}");
    assert!(!html.contains("confidential"), "got: {html}");
    assert_eq!(
        html.matches(UNPUBLISHED_NOTE_LINK_PLACEHOLDER).count(),
        3,
        "got: {html}"
    );
}

#[test]
fn bare_url_to_published_note_is_left_alone() {
    let mut link_map = LinkMap::new();
    link_map.insert(
        "01jh5k3q2x9y8w7v6t5s4r3q2p",
        "index.html",
        "note-a-01jh5k3q2x9y8w7v6t5s4r3q2p",
    );
    let html = publish_html(
        "see syllepsis://note/note-a-01jh5k3q2x9y8w7v6t5s4r3q2p",
        &link_map,
    );
    assert!(
        html.contains("syllepsis://note/note-a-01jh5k3q2x9y8w7v6t5s4r3q2p"),
        "got: {html}"
    );
}

#[test]
fn scheme_detection_follows_browser_normalization() {
    use super::render_safety::is_allowed_link_destination as allowed;
    assert!(!allowed("\u{1}javascript:x", false));
    assert!(!allowed("java\tscript:x", false));
    assert!(!allowed("JAVASCRIPT:x", false));
    assert!(!allowed("syllepsis://note/x", false));
    assert!(allowed("syllepsis://note/x", true));
    assert!(allowed("", false));
    assert!(
        allowed("a/b:c", false),
        "colon after a slash is a relative path"
    );
    assert!(allowed("?q=a:b", false));
    assert!(allowed("//example.com/x", false));
}
