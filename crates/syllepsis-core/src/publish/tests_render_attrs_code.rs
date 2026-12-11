//! Publish-path leaks outside plain text: heading attribute blocks (`{onclick=...}`) and
//! unpublished-note URLs inside inline code or code blocks.

use super::links::LinkMap;
use super::*;
use crate::config::PageMode;
use pulldown_cmark::Options;

fn publish_html(
    markdown: &str,
    render_code_block: &dyn Fn(&str, &str) -> Option<String>,
) -> String {
    let link_map = LinkMap::new();
    let ctx = LinkRewriteContext {
        link_map: &link_map,
        current_page: "index.html",
        mode: PageMode::Single,
    };
    let mut html = String::new();
    push_html_for_publish(
        &mut html,
        markdown,
        Options::all(),
        render_code_block,
        Some(&ctx),
    );
    html
}

#[test]
fn heading_attribute_blocks_never_reach_a_published_page() {
    let html = publish_html(
        "## Hi {onclick=alert(1) style=color:red}\n\n### Two {#keep .cls onmouseover=x}",
        &|_, _| None,
    );
    assert!(!html.contains("onclick"), "got: {html}");
    assert!(!html.contains("onmouseover"), "got: {html}");
    assert!(!html.contains("style="), "got: {html}");
    assert!(html.contains("id=\"keep\""), "explicit id kept: {html}");
    assert!(html.contains("class=\"cls\""), "classes kept: {html}");
}

#[test]
fn heading_attribute_blocks_never_reach_the_standalone_site_or_export() {
    let site = render_site("T", "## Hi {onclick=alert(1)}");
    assert!(!site.contains(" onclick="), "got: {site}");
    // The export parser has no heading-attribute extension: the block stays visible text.
    let export = build_export_html(
        "T",
        "## Hi {onclick=alert(1)}",
        &|_, _| None,
        &|_| None,
        None,
    );
    assert!(!export.contains(" onclick="), "got: {export}");
}

#[test]
fn unpublished_note_urls_in_inline_code_and_code_blocks_are_scrubbed() {
    let gone = "note-confidential-plan-01jh5k9z8y7x6w5v4t3s2r1q0n";
    let markdown = format!(
        "see `syllepsis://note/{gone}` here\n\n```text\nlink syllepsis://note/{gone}\n```\n"
    );
    let html = publish_html(&markdown, &|_, _| None);
    assert!(!html.contains("confidential"), "got: {html}");
    assert_eq!(
        html.matches(UNPUBLISHED_NOTE_LINK_PLACEHOLDER).count(),
        2,
        "got: {html}"
    );
}

#[test]
fn code_block_plugin_sees_scrubbed_text() {
    let gone = "note-confidential-plan-01jh5k9z8y7x6w5v4t3s2r1q0n";
    let markdown = format!("```rust\nsyllepsis://note/{gone}\n```\n");
    let seen = std::cell::RefCell::new(String::new());
    let html = publish_html(&markdown, &|_, code| {
        seen.borrow_mut().push_str(code);
        Some(format!("<span>{code}</span>"))
    });
    assert!(
        !seen.borrow().contains("confidential"),
        "plugin saw: {}",
        seen.borrow()
    );
    assert!(!html.contains("confidential"), "got: {html}");
}
