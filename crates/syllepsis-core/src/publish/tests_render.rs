//! Rendering behavior of the markdown→HTML pipeline (heading ids, link rewriting, plugin chrome).

use super::*;
use crate::config::PageMode;
use links::LinkMap;
use pulldown_cmark::Options;

#[test]
fn push_html_with_plugins_leaves_headings_and_links_untouched() {
    let mut html = String::new();
    push_html_with_plugins(
        &mut html,
        "## Chapter\n\n[dead link](syllepsis://note/note-x-01jh5k3q2x9y8w7v6t5s4r3q2p)",
        Options::empty(),
        &|_, _| None,
    );
    // No link_ctx passed → old behavior exactly: no heading id, dead link passes through.
    assert!(html.contains("<h2>Chapter</h2>"));
    assert!(html.contains("href=\"syllepsis://note/note-x-01jh5k3q2x9y8w7v6t5s4r3q2p\""));
}

#[test]
fn publish_pipeline_assigns_heading_ids_when_link_ctx_present() {
    let mut html = String::new();
    let link_map = LinkMap::new();
    let ctx = LinkRewriteContext {
        link_map: &link_map,
        current_page: "index.html",
        mode: PageMode::Single,
    };
    push_html_for_publish(
        &mut html,
        "## My Section\n\nHello.",
        Options::empty(),
        &|_, _| None,
        Some(&ctx),
    );
    assert!(
        html.contains("<h2 id=\"my-section\">My Section</h2>"),
        "got: {html}"
    );
}

#[test]
fn publish_pipeline_dedupes_heading_ids_across_notes_on_one_page() {
    let mut html = String::new();
    let link_map = LinkMap::new();
    let ctx = LinkRewriteContext {
        link_map: &link_map,
        current_page: "index.html",
        mode: PageMode::Single,
    };
    push_html_for_publish(
        &mut html,
        "## Overview\n\nA.\n\n## Overview\n\nB.",
        Options::empty(),
        &|_, _| None,
        Some(&ctx),
    );
    assert!(html.contains("id=\"overview\""));
    assert!(html.contains("id=\"overview-2\""));
}

#[test]
fn publish_pipeline_rewrites_resolved_link_and_drops_unresolved_one() {
    let mut html = String::new();
    let mut link_map = LinkMap::new();
    link_map.insert(
        "01jh5k3q2x9y8w7v6t5s4r3q2p",
        "chapters/kitchen.html",
        "note-target-01jh5k3q2x9y8w7v6t5s4r3q2p",
    );
    let ctx = LinkRewriteContext {
        link_map: &link_map,
        current_page: "index.html",
        mode: PageMode::PerChapter,
    };
    push_html_for_publish(
        &mut html,
        "See [resolved](syllepsis://note/note-target-01jh5k3q2x9y8w7v6t5s4r3q2p) and \
         [excluded](syllepsis://note/note-gone-01jh5k9z8y7x6w5v4t3s2r1q0n) notes.",
        Options::empty(),
        &|_, _| None,
        Some(&ctx),
    );
    assert!(html.contains(
        "href=\"chapters/kitchen.html#note-target-01jh5k3q2x9y8w7v6t5s4r3q2p\">resolved</a>"
    ));
    // Unresolved link: tags and label replaced by the placeholder, nothing about the target leaks.
    assert_eq!(
        html.matches("<a ").count(),
        1,
        "only the resolved link should be an anchor: {html}"
    );
    assert!(html.contains(UNPUBLISHED_NOTE_LINK_PLACEHOLDER));
    assert!(!html.contains(">excluded<") && !html.contains(" excluded "));
    assert!(!html.contains("note-gone"));
}

#[test]
fn renders_markdown_into_a_self_contained_page() {
    let html = render_site("My Book", "## Chapter\n\nHello **world**.");
    assert!(html.contains("<title>My Book</title>"));
    assert!(html.contains("<h2>Chapter</h2>"));
    assert!(html.contains("<strong>world</strong>"));
    // Inlined styles → no external asset references.
    assert!(html.contains("<style>"));
    assert!(!html.contains("href="));
}

#[test]
fn title_is_escaped() {
    let html = render_site("A & B <x>", "");
    assert!(html.contains("A &amp; B &lt;x&gt;"));
}

#[test]
fn plugin_code_blocks_are_wrapped_in_host_owned_markup() {
    let mut html = String::new();
    push_html_with_plugins(
        &mut html,
        "Before\n\n```python\nprint('hello')\n```\n\nAfter",
        Options::empty(),
        &|lang, code| {
            assert_eq!(lang, "python");
            assert_eq!(code, "print('hello')");
            Some("<pre class=\"plugin-codeblock\"><code>print('hello')</code></pre>".to_string())
        },
    );

    assert!(
        html.contains(
            "<div class=\"syl-plugin-render syl-plugin-render--code-block\" data-language=\"python\">"
        ),
        "expected host wrapper around plugin HTML, got: {html}"
    );
    assert!(html.contains("<pre class=\"plugin-codeblock\"><code>print('hello')</code></pre>"));
    assert!(html.contains("Before"));
    assert!(html.contains("After"));
}

#[test]
fn long_plugin_code_block_preserves_plugin_html_inside_wrapper() {
    let long_line = "x = 'this_is_a_very_long_python_string_that_should_scroll_inside_the_code_block_instead_of_expanding_the_book_view'";
    let markdown = format!("```python\n{long_line}\n```");
    let mut html = String::new();

    push_html_with_plugins(&mut html, &markdown, Options::empty(), &|lang, code| {
        assert_eq!(lang, "python");
        assert_eq!(code, long_line);
        Some(format!(
            "<pre class=\"plugin-codeblock\"><code>{code}</code></pre>"
        ))
    });

    assert!(html.contains("syl-plugin-render--code-block"));
    assert!(html.contains("data-language=\"python\""));
    assert!(html.contains(long_line));
    assert!(html.contains("<pre class=\"plugin-codeblock\"><code>"));
}
