use super::*;

fn heading(text: &str) -> RenderItem {
    RenderItem::Heading {
        level: 2,
        depth: 0,
        text: text.into(),
        category: "c".into(),
    }
}

#[test]
fn category_heading_text_is_markdown_escaped_and_single_line() {
    let md = to_markdown(&[heading(
        "<script>alert(1)</script> [x](javascript:y)\n# not a heading",
    )]);
    assert_eq!(md.lines().count(), 1, "got: {md}");
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, pulldown_cmark::Parser::new(&md));
    assert!(!html.contains("<script>"), "got: {html}");
    assert!(!html.contains("href"), "got: {html}");
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt; [x](javascript:y) # not a heading"),
        "got: {html}"
    );
}

#[test]
fn plain_heading_text_is_unchanged() {
    assert_eq!(to_markdown(&[heading("Kitchen notes")]), "## Kitchen notes");
}
