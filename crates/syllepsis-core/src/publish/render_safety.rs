//! Safety filters for the markdown→HTML pipeline in [`super::render`]: which link/image
//! destinations may become `href`/`src`, how raw HTML in notes is neutralized (keeping only the
//! host's own note anchors), and the allowlist sanitizer for plugin-rendered HTML.
//!
//! Published and exported pages are shared beyond the app, so note text must never become active
//! markup there. The in-app preview keeps raw HTML (cloze buttons are injected as raw HTML) but
//! still gets the link and plugin filters.

use std::sync::LazyLock;

use pulldown_cmark::{CowStr, Event, Tag, TagEnd};

/// URL schemes a published/exported link may point at; anything else renders as its label only.
const ALLOWED_LINK_SCHEMES: &[&str] = &["http", "https", "mailto"];
/// Image sources load automatically, so `mailto:` makes no sense there.
const ALLOWED_IMAGE_SCHEMES: &[&str] = &["http", "https"];
/// The app's own scheme (`syllepsis://note/...`), meaningful only inside the app.
const APP_LINK_SCHEME: &str = "syllepsis";

/// What a markdown rendering may let through. One value per rendering surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MarkdownRenderPolicy {
    /// Render raw HTML events as visible text instead of markup.
    pub escape_raw_html: bool,
    /// While escaping, still keep the exact anchor shapes the publish pipeline writes itself
    /// (`<span id=..></span>`, `<div id=..></div>`), so deep links keep working.
    pub keep_host_note_anchors: bool,
    /// Allow `syllepsis:` links (in-app preview only; dead outside the app).
    pub allow_app_scheme_links: bool,
    /// Render a single newline inside a paragraph as a visible line break (`<br />`), as
    /// Obsidian does. Notes are written line by line, so the author's line breaks should show.
    pub soft_breaks_as_hard_breaks: bool,
}

impl MarkdownRenderPolicy {
    /// In-app note preview: raw HTML passes (cloze buttons), app links work.
    pub const IN_APP_PREVIEW: MarkdownRenderPolicy = MarkdownRenderPolicy {
        escape_raw_html: false,
        keep_host_note_anchors: false,
        allow_app_scheme_links: true,
        soft_breaks_as_hard_breaks: true,
    };
    /// Standalone HTML export: no raw HTML, no app links.
    pub const STANDALONE_EXPORT: MarkdownRenderPolicy = MarkdownRenderPolicy {
        escape_raw_html: true,
        keep_host_note_anchors: false,
        allow_app_scheme_links: false,
        soft_breaks_as_hard_breaks: true,
    };
    /// Published site: no raw HTML except host anchors; note links are resolved before filtering.
    pub const PUBLISHED_SITE: MarkdownRenderPolicy = MarkdownRenderPolicy {
        escape_raw_html: true,
        keep_host_note_anchors: true,
        allow_app_scheme_links: false,
        soft_breaks_as_hard_breaks: true,
    };
}

/// Whether a link destination may be emitted as an `href`. Relative paths, fragments, and the
/// allowlisted schemes pass; any other scheme (`javascript:`, `data:`, `vbscript:`, ...) fails.
pub(crate) fn is_allowed_link_destination(destination: &str, allow_app_scheme: bool) -> bool {
    match url_scheme(destination) {
        None => true,
        Some(scheme) => {
            ALLOWED_LINK_SCHEMES.contains(&scheme.as_str())
                || (allow_app_scheme && scheme == APP_LINK_SCHEME)
        }
    }
}

/// Whether an image source may be emitted as a `src`.
pub(crate) fn is_allowed_image_source(source: &str) -> bool {
    match url_scheme(source) {
        None => true,
        Some(scheme) => ALLOWED_IMAGE_SCHEMES.contains(&scheme.as_str()),
    }
}

/// The lowercased scheme of a URL the way a browser parses it, or `None` for a relative URL.
/// Browsers drop leading C0 controls/spaces and every tab/newline before parsing, so
/// `" java\tscript:"` is still `javascript:`; mirror that so such tricks can't slip through.
fn url_scheme(url: &str) -> Option<String> {
    let normalized: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let scheme_end = normalized.find([':', '/', '?', '#'])?;
    if !normalized[scheme_end..].starts_with(':') {
        return None;
    }
    let candidate = &normalized[..scheme_end];
    let mut chars = candidate.chars();
    let starts_alpha = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let rest_valid = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    // Not a syntactically valid scheme → the browser resolves it as a relative path.
    (starts_alpha && rest_valid).then(|| candidate.to_ascii_lowercase())
}

/// Replace raw HTML events with plain text. With `keep_host_note_anchors`, the two anchor shapes
/// the publish pipeline writes are re-emitted in canonical form (never the input string, so
/// attribute smuggling can't ride along); every other HTML fragment becomes visible text.
pub(crate) fn neutralize_raw_html<'a>(
    events: Vec<Event<'a>>,
    keep_host_note_anchors: bool,
) -> Vec<Event<'a>> {
    let mut output = Vec::with_capacity(events.len());
    let mut iter = events.into_iter().peekable();
    while let Some(event) = iter.next() {
        match event {
            Event::Start(Tag::HtmlBlock) => {
                let mut block = String::new();
                for inner in iter.by_ref() {
                    match inner {
                        Event::End(TagEnd::HtmlBlock) => break,
                        Event::Html(text) | Event::Text(text) | Event::InlineHtml(text) => {
                            block.push_str(&text)
                        }
                        _ => {}
                    }
                }
                match host_anchor_block(&block, keep_host_note_anchors) {
                    Some(anchor) => output.push(Event::Html(anchor.into())),
                    None => {
                        output.push(Event::Start(Tag::Paragraph));
                        output.push(Event::Text(block.trim_end().to_string().into()));
                        output.push(Event::End(TagEnd::Paragraph));
                    }
                }
            }
            Event::InlineHtml(text) => {
                let anchor_id = keep_host_note_anchors
                    .then(|| span_anchor_open_id(&text))
                    .flatten();
                let closes_next = matches!(iter.peek(), Some(Event::InlineHtml(next)) if next.as_ref() == "</span>");
                match anchor_id {
                    Some(id) if closes_next => {
                        iter.next();
                        output.push(Event::InlineHtml(
                            format!("<span id=\"{id}\"></span>").into(),
                        ));
                    }
                    _ => output.push(Event::Text(text)),
                }
            }
            Event::Html(text) => output.push(Event::Text(text)),
            other => output.push(other),
        }
    }
    output
}

/// Canonical anchor HTML if a raw HTML block is exactly one host anchor.
fn host_anchor_block(block: &str, keep_host_note_anchors: bool) -> Option<String> {
    if !keep_host_note_anchors {
        return None;
    }
    let trimmed = block.trim();
    if let Some(id) = wrapped_anchor_id(trimmed, "<div id=\"", "\"></div>") {
        return Some(format!("<div id=\"{id}\"></div>\n"));
    }
    wrapped_anchor_id(trimmed, "<span id=\"", "\"></span>")
        .map(|id| format!("<span id=\"{id}\"></span>\n"))
}

/// The id of an exact `<span id="ID">` opening tag.
fn span_anchor_open_id(tag: &str) -> Option<&str> {
    wrapped_anchor_id(tag, "<span id=\"", "\">")
}

fn wrapped_anchor_id<'s>(text: &'s str, prefix: &str, suffix: &str) -> Option<&'s str> {
    let id = text.strip_prefix(prefix)?.strip_suffix(suffix)?;
    is_anchor_id(id).then_some(id)
}

/// Note ids and `cat-<slug>` anchors only ever use these characters.
fn is_anchor_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Allowlist for plugin HTML: the structure the bundled `syntax-highlight` plugin emits
/// (`<pre class data-language><code><span class="tok-…">`) and nothing that can run script or
/// load resources. `style` is deliberately not allowed: no bundled plugin needs it and it opens
/// CSS-based exfiltration on a public page.
static PLUGIN_HTML_SANITIZER: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| {
    let mut builder = ammonia::Builder::empty();
    builder
        .add_tags(["pre", "code", "span", "div", "br", "b", "i", "em", "strong"])
        .add_generic_attributes(["class"])
        .add_tag_attributes("pre", ["data-language"])
        .add_tag_attributes("code", ["data-language"])
        .add_clean_content_tags(["script", "style"])
        .strip_comments(true);
    builder
});

/// Sanitize plugin-rendered HTML before it is inserted into any page.
pub(crate) fn sanitize_plugin_html(plugin_html: &str) -> String {
    PLUGIN_HTML_SANITIZER.clean(plugin_html).to_string()
}

/// Drop `{key=value}` attributes from heading attribute blocks. pulldown-cmark writes their names
/// verbatim, so `## Hi {onclick=...}` would become an event handler. The `{#id}` and `{.class}`
/// parts are kept: both are written as escaped values of fixed attribute names.
pub(crate) fn strip_heading_attributes(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    events
        .into_iter()
        .map(|event| match event {
            Event::Start(Tag::Heading {
                level, id, classes, ..
            }) => Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs: Vec::new(),
            }),
            other => other,
        })
        .collect()
}

/// In a publish, replace every bare `syllepsis://note/<id>` mention in plain text whose target is
/// unpublished with `placeholder`, so the id's title slug can't leak. `is_published(id)` decides.
pub(crate) fn scrub_unpublished_bare_note_urls<'a>(
    text: CowStr<'a>,
    is_published: &dyn Fn(&str) -> bool,
    placeholder: &str,
) -> CowStr<'a> {
    const PREFIX: &str = "syllepsis://note/";
    if !text.contains(PREFIX) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest: &str = &text;
    while let Some(start) = rest.find(PREFIX) {
        out.push_str(&rest[..start]);
        let after_prefix = &rest[start + PREFIX.len()..];
        let id_len = after_prefix
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(after_prefix.len());
        let id = &after_prefix[..id_len];
        // Swallow a trailing `#fragment` too: section slugs can echo private headings.
        let mut consumed = PREFIX.len() + id_len;
        if after_prefix[id_len..].starts_with('#') {
            let fragment = &after_prefix[id_len + 1..];
            let fragment_len = fragment
                .find(|c: char| c.is_whitespace())
                .unwrap_or(fragment.len());
            consumed += 1 + fragment_len;
        }
        if is_published(id) {
            out.push_str(&rest[start..start + consumed]);
        } else {
            out.push_str(placeholder);
        }
        rest = &rest[start + consumed..];
    }
    out.push_str(rest);
    out.into()
}
